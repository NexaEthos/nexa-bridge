// Wiki: docs/wiki/assistant-link.md#desktop
(() => {
  const { invoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;
  const el = (id) => document.getElementById(id);
  let busy = false;
  let changed = false;
  let state = null;
  let chats = [];
  let listing = 0;

  function error(message) {
    el("assistant-error").textContent = message;
    el("assistant-error").hidden = !message;
  }

  function controls() {
    for (const item of el("assistant-panel").querySelectorAll("button, input, select")) item.disabled = busy;
  }

  async function operation(run) {
    if (busy) return;
    busy = true;
    error("");
    controls();
    try {
      await run();
    } catch (failure) {
      changed = true;
      error(failure.message ?? String(failure));
    }
    try {
      // The link's process may have changed state while the operation ran, or the operation stopped halfway.
      while (changed) {
        changed = false;
        await read(false);
      }
    } catch (failure) {
      error(String(failure));
    }
    busy = false;
    controls();
  }

  function headline() {
    if (!state.paired) return "Not linked on this Mac";
    if (!state.workspace) return "Waiting for your approval in the browser";
    if (!state.on) return "Off on this Mac";
    if (!state.up) return "Starting…";
    return {
      on: "Listening: the wake is on in Agora",
      off: "Listening, but the wake is off in Agora",
      no_answer: "Agora is not answering: Bridge keeps trying",
    }[state.agora] ?? "Asking Agora…";
  }

  // What the switch in Agora means for the chat; its page opens in a new browser tab, which may ask for a sign-in.
  function meaning() {
    if (!state.workspace) return "";
    const said = state.up && {
      on: "A mention of you, or a message in a discussion you chose, wakes this chat.",
      off: "Nothing wakes this chat until you turn the wake on in Agora.",
    }[state.agora];
    const page = "Open in Agora shows the switch and the discussions; your browser may ask you to sign in first.";
    return said ? `${said} ${page}` : page;
  }

  const short = (title) => (title.length > 60 ? `${title.slice(0, 60)}…` : title);

  function described(chat) {
    const when = new Date(chat.used_at * 1000).toLocaleString([], { dateStyle: "medium", timeStyle: "short" });
    return [short(chat.title), chat.folder, when].filter(Boolean).join(" · ");
  }

  // The chosen chat stays in the list even when Codex no longer shows it, so that nothing changes by itself.
  function offer(chosen, title) {
    const options = chats.map((chat) => new Option(described(chat), chat.id));
    if (chosen && !chats.some((chat) => chat.id === chosen)) options.unshift(new Option(short(title || chosen), chosen));
    const none = new Option("Choose a chat", "");
    none.disabled = true;
    el("assistant-chat").replaceChildren(none, ...options);
    el("assistant-chat").value = chosen;
  }

  function titleOf(id) {
    return chats.find((chat) => chat.id === id)?.title ?? (id === state?.chat ? state.chat_title : null);
  }

  // Ask Codex for its chats; the panel stays usable meanwhile, and only the last answer asked for counts.
  async function list() {
    const mine = ++listing;
    const codex = el("assistant-codex").value.trim();
    const note = el("assistant-chats-note");
    if (!codex) {
      el("assistant-place").open = true;
      note.textContent = "Codex was not found on this Mac. Install it, or say below where it is.";
      return;
    }
    note.textContent = "Asking Codex for your chats…";
    let answer = [];
    let said = "";
    let failed = false;
    try {
      answer = await invoke("assistant_chats", { codex });
      if (!answer.length) said = "Codex has no chats yet. Start one in Codex, then refresh.";
    } catch (failure) {
      said = String(failure);
      failed = true;
    }
    if (mine !== listing) return;
    if (failed) el("assistant-place").open = true;
    const chosen = el("assistant-chat").value;
    const title = titleOf(chosen);
    chats = answer;
    note.textContent = said;
    offer(chosen, title);
  }

  function render(next, fill) {
    state = next;
    el("assistant-status").textContent = headline();
    el("assistant-workspace").textContent = state.workspace ? `Workspace: ${state.workspace}` : "";
    el("assistant-agora").textContent = meaning();
    el("assistant-detail").textContent = state.detail || "";
    el("assistant-detail").hidden = !state.detail;
    if (fill) {
      el("assistant-codex").value = state.codex;
      offer(state.chat, state.chat_title);
    }
    const pending = state.paired && !state.workspace;
    el("assistant-pairing").hidden = !pending;
    el("assistant-code").textContent = state.pairing_code || "";
    el("assistant-expiry").textContent = state.expires_at
      ? `Expires: ${new Date(state.expires_at * 1000).toLocaleString()}` : "";
    el("assistant-name-field").hidden = state.paired;
    el("assistant-pair").hidden = state.paired;
    el("assistant-save").hidden = !state.paired;
    el("assistant-turn").hidden = !state.workspace;
    el("assistant-turn").textContent = state.on ? "Turn off" : "Turn on";
    el("assistant-manage").hidden = !state.workspace;
    el("assistant-forget").hidden = !state.paired;
  }

  async function act(action) {
    render(await invoke("assistant_action", { action }), true);
  }

  function choice() {
    const [codex, chat] = [el("assistant-codex").value.trim(), el("assistant-chat").value];
    if (!codex) throw new Error("Say where Codex is.");
    if (!chat) throw new Error("Choose the chat to wake.");
    return { codex, chat, chat_title: titleOf(chat) };
  }

  el("assistant-pair").addEventListener("click", () => operation(async () => {
    const [api, approval] = [el("assistant-api").value.trim(), el("assistant-approval").value.trim()];
    if (!api) throw new Error("Enter your Agora address before connecting.");
    const label = el("assistant-name").value.trim();
    if (!label) throw new Error("Enter a name for this Mac in Agora.");
    render(await invoke("assistant_begin", {
      request: { api_origin: api, approval_origin: approval, label, choice: choice() },
    }), true);
  }));
  el("assistant-save").addEventListener("click", () => operation(async () => {
    render(await invoke("assistant_choose", { choice: choice() }), true);
  }));
  el("assistant-open").addEventListener("click", () => operation(() => act("open_approval")));
  el("assistant-check").addEventListener("click", () => operation(() => act("check")));
  el("assistant-new-code").addEventListener("click", () => operation(() => act("new_code")));
  el("assistant-turn").addEventListener("click", () => operation(() => act(state.on ? "turn_off" : "turn_on")));
  el("assistant-manage").addEventListener("click", () => operation(() => act("manage")));
  el("assistant-forget").addEventListener("click", () => {
    el("assistant-confirm").returnValue = "cancel";
    el("assistant-confirm").showModal();
  });
  el("assistant-confirm").addEventListener("close", () => {
    if (el("assistant-confirm").returnValue === "confirm") void operation(() => act("forget"));
  });

  async function read(fill) {
    const { settings } = await invoke("get_state");
    if (!el("assistant-api").value) {
      el("assistant-api").value = settings.agora_url;
      el("assistant-approval").value = settings.approval_url;
    }
    render(await invoke("assistant_state"), fill);
  }

  el("assistant-chats").addEventListener("click", () => void list());
  el("assistant-codex").addEventListener("change", () => void list());
  el("tab-assistant").addEventListener("click", () => {
    void operation(() => read(true)).then(list);
  });
  // Back from the browser: the approval may be there.
  window.addEventListener("focus", () => {
    if (el("assistant-panel").hidden || !state?.pairing_code) return;
    void operation(() => act("check"));
  });
  void listen("assistant", () => {
    if (busy) changed = true;
    else if (!el("assistant-panel").hidden) void operation(() => read(false));
  });
  // The link exists on macOS only: elsewhere its section stays out of sight.
  void invoke("get_state").then(({ build }) => {
    el("tab-assistant").hidden = !build.target.includes("apple-darwin");
  });
})();
