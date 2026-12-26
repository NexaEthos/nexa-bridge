# The assistant link

> Source: `crates/assistant-link`. The workspace's side: Agora's `docs/wiki/assistant-wake.md`; the doors it uses:
> [robot.md#wakes](robot.md#wakes).

## What it is

A small program on the person's computer that wakes her coding assistant when a message arrives in Agora. Agora
hands the link a **wake** — two integers, the discussion and the message — and the link queues one fixed text to
Codex with Codex's own CLI. Codex then reads the message with its own Nexa MCP connection. The link reads nothing of
Agora, holds no MCP token and runs nothing that comes from the cloud.

It is not the Bridge. The Bridge pairs it, keeps its credential and carries its three doors (`nexa-robot wakes`,
`wake-taken`, `wake-outcome`); the link holds the loop and acts with the assistant's own permissions.

## Pairing

The link is a declared `gateway` with one capability, the actuation `assistant.wake`. Its person pairs it and
approves it herself, choosing in the browser the MCP connection her assistant reads Agora with:

```sh
nexa-assistant-link declaration > "$HOME/.nexa-hardware/link-declaration.json"
nexa-robot pair-declared "$HOME/.nexa-hardware/link.json" <API-origin> <approval-origin> gateway \
  "$HOME/.nexa-hardware/link-declaration.json" "Codex on my Mac"
```

## The configuration

One JSON file she writes once; every path absolute, nothing else accepted:

```json
{
  "robot": "/Applications/Nexa Bridge.app/Contents/MacOS/nexa-robot",
  "state": "/Users/me/.nexa-hardware/link.json",
  "workspace": "my-workspace",
  "codex": "/Users/me/.local/bin/codex",
  "thread": "01a2707d-632e-7712-b867-c7baaa4bd3bb"
}
```

`codex` is the CLI she chose and `thread` the Codex thread to wake (a chat in Codex's VS Code extension or in the
ChatGPT app for Mac, with Codex open), by its id or by its exact name: `codex queue --thread` takes either.

## The desktop {#desktop}

The Mac app does all of the above from its **Assistant** tab, so nobody writes a file by hand. The tab is there on
macOS alone, because v1 wakes Codex on a Mac; the Mac bundle carries `nexa-robot` and `nexa-assistant-link` beside
its two other sidecars.

1. **Pair.** The panel writes the declaration, runs `nexa-robot pair-declared` and opens the approval page. The
   person approves in the browser and chooses the MCP connection; the app never approves anything. The link has an
   Agora address of its own, the models' one to begin with, so it can lead to another Agora than the models do. A
   code lasts as long as Agora says. When it expired or was refused there, **Ask for a new code** keeps the address,
   the name and the chat and makes a new proof; an approval given meanwhile is taken instead. The state file is
   replaced only once Agora gave the new code.
2. **Choose.** The chat to wake, from the list Codex itself gives; the app keeps its session id, which a new name
   does not change. The Codex program is found where its installers put it (`~/.local/bin`, Homebrew,
   `/usr/local/bin`) or inside the ChatGPT app, and the person says where it is only when it is elsewhere. The VS Code
   extension's own copy is not looked for: its path carries a version and goes at the next update.
3. **Run.** Once the approval is there the app starts the link and keeps it running, again at the next start of the
   app. The panel's switch is the computer's own: Agora's switch for the link stays off until the person turns it on
   there, and no wake arrives before that. The panel says both apart: that Bridge listens, and whether the wake is on
   in Agora, off there, or Agora gives no answer. It hears it from the link, at once after a change in Agora.
4. **Manage.** **Open in Agora** opens `/integrations/assistant` on the approval origin: the computers linked, each
   with the page where the person turns it on and says what wakes Codex. It is a new browser tab, and a session of
   Agora lives in its own tab unless the person chose to stay signed in on the device: the tab may ask for a sign-in,
   then lands on the same page. The panel says so.

The list is `codex app-server`'s `thread/list`, asked on its stdio when the tab opens, read to its last page and closed
at once: a chat's name (or the first line it opens with), its folder and its last use. Nothing of it leaves the Mac or
is written down but the chosen chat's id and title. The panel stays usable while Codex answers, and asking again drops
the list still on its way.

The app's settings live in `assistant/` under its configuration directory, readable by their owner alone. The app
holds the link's stdin (`ASSISTANT_LINK_SUPERVISOR_PIPE=true`), so the link stops with the app however the app ends.
When Agora refuses the link, the panel turns it off and shows Agora's reason. A link that stops for any other cause
starts again on the same ladder as the other sidecars ([desktop.md#sidecar-lifecycle](desktop.md#sidecar-lifecycle)).

## The loop

`nexa-assistant-link run <config.json>`:

1. **Ask.** `nexa-robot wakes <state> <workspace> 30`, one long poll after another. The first ask, and the first
   after a failure, wait 0 seconds: what Agora says of the link is known at once. The link prints it on standard output
   as one JSON word a line, `"on"`, `"off"` or `"no_answer"`, each time it changes; its log goes to standard error.
2. **Take, then act.** For each wake not handled yet: `wake-taken`; then
   `codex queue --thread=<thread> --message "New message in Agora: discussion <d>, message <m>. Read it with your
   Nexa tools and answer if it concerns you."` — separate arguments, no shell, the text filled only with the two
   integers the link checked as integers.
3. **Report.** `wake-outcome` with `{"outcome": "queued"}` when `codex queue` exits 0, else `{"outcome": "failed",
   "detail"}` with its exit status and first error line. Queued is not a turn: Agora's read receipt proves the turn.

A refusal the person has to resolve (the link revoked, its connection inactive, the person gone) ends the link: it
prints Agora's words and exits 77, because asking again would change nothing. When Agora asks it to wait, the link
waits the time Agora names. A server error or a transport failure rests it 1, 2, 4… seconds, at most five minutes.
`codex queue` that gives no answer in
two minutes is reported failed. With Codex closed the message waits in Agora; the outcome says what Codex answered.

## Changelog

- 2026-12-26 — The panel no longer says that the wake is on when it is off in Agora: the link tells what Agora answers.
  A code that ended is asked again with one button. Both came out of the first wake proved on a person's Mac.
- 2026-12-26 — The Mac app lists the Codex chats to choose from, and finds Codex inside the ChatGPT app: a chat's exact
  name and a program's path were too much to ask of a person.
- 2026-12-25 — The app's button opens the page of the computers linked, `/integrations/assistant`.
- 2026-12-22 — The Mac app pairs, configures and runs the link. A refusal the person must resolve ends the link
  instead of being asked again every minute; a thread may be given by its exact name.
- 2026-12-14 — The link: `declaration` and `run`, over the Bridge's wake doors (Agora's assistant-wake design, Max's
  yes to the Codex v1 build).
