<script lang="ts">
  import { onMount } from "svelte";
  import { api, type HotkeyInfo } from "../../lib/api";
  import Icon from "../../lib/Icon.svelte";

  let { onClose }: { onClose: () => void } = $props();

  let info = $state<HotkeyInfo | null>(null);
  let recording = $state<string | null>(null);
  let busy = $state(false);
  let error = $state("");

  const order = ["toggle", "faster", "slower", "back", "forward", "restart", "visibility", "lock", "mode"];

  const local: [string, string][] = [
    ["Space", "Play / pause"],
    ["↑ ↓", "Faster / slower"],
    ["PgUp PgDn ← →", "Jump back / forward"],
    ["Home", "Back to start"],
    ["+ −", "Text size"],
    ["M", "Mirror"],
    ["F", "Full screen"],
    ["L", "Lock"],
    ["Scroll", "Move by hand"],
    ["Click a word", "Read from there"],
  ];

  function pretty(accel: string) {
    return accel
      .split("+")
      .map((p) =>
        ({ Equal: "=", Minus: "−", PageUp: "PgUp", PageDown: "PgDn", Space: "Space", Up: "↑", Down: "↓", Left: "←", Right: "→" })[p] ??
        p.replace(/^Key/, "").replace(/^Digit/, ""),
      );
  }

  function accelFrom(e: KeyboardEvent): string | null {
    const mods: string[] = [];
    if (e.ctrlKey) mods.push("Ctrl");
    if (e.altKey) mods.push("Alt");
    if (e.shiftKey) mods.push("Shift");
    if (e.metaKey) mods.push("Super");
    const c = e.code;
    let key: string | null = null;
    if (/^Key[A-Z]$/.test(c)) key = c.slice(3);
    else if (/^Digit\d$/.test(c)) key = c.slice(5);
    else if (/^F\d{1,2}$/.test(c)) key = c;
    else if (c.startsWith("Arrow")) key = c.slice(5);
    else if (["Space", "Equal", "Minus", "PageUp", "PageDown", "Home", "End", "Insert", "Delete", "Comma", "Period", "Slash"].includes(c)) key = c;
    if (!key) return null;
    if (!mods.length && !/^F\d/.test(key)) return null; // a bare key would steal typing everywhere
    return [...mods, key].join("+");
  }

  async function onKey(e: KeyboardEvent) {
    if (!recording || !info) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") {
      recording = null;
      return;
    }
    if (e.key === "Backspace") {
      await save({ ...info.bindings, [recording]: "" });
      return;
    }
    const accel = accelFrom(e);
    if (!accel) return;
    const clash = Object.entries(info.bindings).find(([a, k]) => k === accel && a !== recording);
    const next = { ...info.bindings, [recording]: accel };
    if (clash) next[clash[0]] = "";
    await save(next);
  }

  async function save(bindings: Record<string, string>) {
    busy = true;
    error = "";
    try {
      info = await api.setHotkeys(bindings);
    } catch (e) {
      error = String(e);
    }
    recording = null;
    busy = false;
  }

  async function gnome(install: boolean) {
    busy = true;
    error = "";
    try {
      info = install ? await api.installGnomeHotkeys() : await api.removeGnomeHotkeys();
    } catch (e) {
      error = String(e);
    }
    busy = false;
  }

  onMount(async () => {
    info = await api.hotkeyInfo();
  });
</script>

<svelte:window onkeydowncapture={onKey} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && !recording && onClose()}>
  <div class="dialog" role="dialog" aria-label="Shortcuts">
    <header>
      <h2>Shortcuts</h2>
      <button class="btn ghost icon" onclick={onClose}><Icon name="close" size={14} /></button>
    </header>

    <div class="content">
      {#if info}
        <h3>Anywhere on your computer</h3>
        {#if info.mode === "gnome"}
          <div class="banner">
            <div>
              <strong>{info.installed ? "Added to GNOME" : "One step needed on GNOME"}</strong>
              <p>
                {#if info.installed}
                  These shortcuts are in GNOME Settings → Keyboard → Custom Shortcuts, so they work even when Reko isn't focused.
                {:else}
                  GNOME on Wayland doesn't let apps listen for keys in the background. Reko can add these as GNOME custom shortcuts instead.
                {/if}
              </p>
            </div>
            <button class="btn" class:primary={!info.installed} disabled={busy} onclick={() => gnome(!info!.installed)}>
              {info.installed ? "Remove" : "Add to GNOME"}
            </button>
          </div>
        {/if}

        <div class="group">
          {#each order as action (action)}
            <div class="row">
              <span class="text">{info.labels[action]}</span>
              <button class="keycap" class:rec={recording === action} disabled={busy} onclick={() => (recording = recording === action ? null : action)}>
                {#if recording === action}
                  Press keys…
                {:else if info.bindings[action]}
                  <span class="keys">{#each pretty(info.bindings[action]) as k, i (i)}<span class="kbd">{k}</span>{/each}</span>
                {:else}
                  <span class="subtle">None</span>
                {/if}
              </button>
            </div>
          {/each}
        </div>
        <p class="hint">Click a shortcut, then press the new keys. Backspace clears it, Escape cancels.</p>
        {#if error}<p class="err">{error}</p>{/if}
        {#each info.errors as e (e)}<p class="err">{e}</p>{/each}

        <h3>In the prompter window</h3>
        <div class="grid">
          {#each local as [k, label] (k)}
            <span class="kbd big">{k}</span><span class="muted">{label}</span>
          {/each}
        </div>
        <p class="hint">Bluetooth presentation clickers work too: they send Page Up and Page Down.</p>
      {:else}
        <div class="spinner"></div>
      {/if}
    </div>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.45);
    z-index: 20;
    border-radius: 10px;
  }
  .dialog {
    width: min(520px, calc(100vw - 40px));
    max-height: calc(100vh - 60px);
    display: flex;
    flex-direction: column;
    border-radius: 12px;
    background: var(--panel);
    box-shadow: var(--dialog-shadow);
    animation: enter 0.16s var(--ease);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 12px 4px 18px;
  }
  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  .content {
    overflow-y: auto;
    padding: 4px 18px 18px;
  }
  h3 {
    margin: 14px 0 8px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 14px;
    margin-bottom: 10px;
    border-radius: var(--r-l);
    background: var(--active);
  }
  .banner p {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--ink-2);
  }
  .keycap {
    min-width: 120px;
    height: 28px;
    padding: 0 8px;
    border-radius: var(--r-s);
    text-align: right;
    color: var(--ink-2);
  }
  .keycap:hover {
    background: var(--hover);
  }
  .keycap.rec {
    box-shadow: inset 0 0 0 1.5px var(--focus);
    color: var(--ink);
  }
  .grid {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 12px;
    align-items: center;
  }
  .kbd.big {
    justify-self: start;
    height: 20px;
    padding: 0 6px;
  }
  .hint {
    margin: 8px 0 0;
    font-size: 11.5px;
    color: var(--ink-3);
  }
  .err {
    margin: 6px 0 0;
    font-size: 12px;
    color: var(--rec);
  }
</style>
