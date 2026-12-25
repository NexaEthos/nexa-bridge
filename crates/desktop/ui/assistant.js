// Wiki: docs/wiki/assistant-link.md#desktop
(() => {
  const { invoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;
  const el = (id) => document.getElementById(id);
  const FIELDS = ["assistant-name", "assistant-codex", "assistant-chat"];
  let busy = false;
  let changed = false;
  let state = null;

  function error(message) {
    el("assistant-error").textContent = message;
    el("assistant-error").hidden = !message;
  }

  function controls() {
    for (const item of el("assistant-panel").querySelectorAll("button, input")) item.disabled = busy;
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
      error(String(failure));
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
    return state.up ? "On: waiting for messages from Agora" : "Starting…";
  }

  function render(next, fill) {
    state = next;
    el("assistant-status").textContent = headline();
    el("assistant-workspace").textContent = state.workspace
      ? `Workspace: ${state.workspace}. In Agora you turn the link on and choose which discussions wake it.` : "";
    el("assistant-detail").textContent = state.detail || "";
    el("assistant-detail").hidden = !state.detail;
    if (fill) {
      el("assistant-codex").value = state.codex;
      el("assistant-chat").value = state.chat;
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

  const choice = () => ({ codex: el("assistant-codex").value.trim(), chat: el("assistant-chat").value.trim() });

  el("assistant-pair").addEventListener("click", () => operation(async () => {
    const [api, approval] = [el("assistant-api").value.trim(), el("assistant-approval").value.trim()];
    if (!api) throw new Error("Enter your Agora address before connecting.");
    const label = el("assistant-name").value.trim();
    const { codex, chat } = choice();
    if (!label || !codex || !chat) throw new Error("Enter a name, where Codex is and the chat to wake.");
    render(await invoke("assistant_begin", {
      request: { api_origin: api, approval_origin: approval, label, codex, chat },
    }), true);
  }));
  el("assistant-save").addEventListener("click", () => operation(async () => {
    render(await invoke("assistant_choose", choice()), true);
  }));
  el("assistant-open").addEventListener("click", () => operation(() => act("open_approval")));
  el("assistant-check").addEventListener("click", () => operation(() => act("check")));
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

  el("tab-assistant").addEventListener("click", () => operation(() => read(true)));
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
