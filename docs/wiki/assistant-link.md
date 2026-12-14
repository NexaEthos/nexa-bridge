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
ChatGPT app for Mac, with Codex open).

## The loop

`nexa-assistant-link run <config.json>`:

1. **Ask.** `nexa-robot wakes <state> <workspace> 30`, one long poll after another.
2. **Take, then act.** For each wake not handled yet: `wake-taken`; then
   `codex queue --thread <thread> --message "New message in Agora: discussion <d>, message <m>. Read it with your
   Nexa tools and answer if it concerns you."` — separate arguments, no shell, the text filled only with the two
   integers the link checked as integers.
3. **Report.** `wake-outcome` with `{"outcome": "queued"}` when `codex queue` exits 0, else `{"outcome": "failed",
   "detail"}` with its exit status and first error line. Queued is not a turn: Agora's read receipt proves the turn.

A refusal of the workspace (exit 2: the link revoked, its connection inactive, the person gone) rests the link one
minute; a transport failure rests it 1, 2, 4… seconds, at most five minutes. `codex queue` that gives no answer in
two minutes is reported failed. With Codex closed the message waits in Agora; the outcome says what Codex answered.

## Changelog

- 2026-12-14 — The link: `declaration` and `run`, over the Bridge's wake doors (Agora's assistant-wake design, Max's
  yes to the Codex v1 build).
