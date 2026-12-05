<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api, type UpdateInfo } from "../../lib/api";
  import Icon from "../../lib/Icon.svelte";

  let { initial, onClose }: { initial: UpdateInfo | null; onClose: () => void } = $props();

  type Phase = "checking" | "available" | "current" | "installing" | "error";
  let phase = $state<Phase>("checking");
  let info = $state<UpdateInfo | null>(null);
  let version = $state("");
  let auto = $state(true);
  let error = $state("");
  let received = $state(0);
  let total = $state<number | null>(null);

  async function check() {
    phase = "checking";
    error = "";
    try {
      info = await api.updateCheck();
      phase = info ? "available" : "current";
    } catch (e) {
      error = String(e);
      phase = "error";
    }
  }

  async function install() {
    phase = "installing";
    received = 0;
    total = null;
    try {
      await api.updateInstall(); // restarts the app when it succeeds
    } catch (e) {
      error = String(e);
      phase = "error";
    }
  }

  async function toggleAuto() {
    auto = await api.updateAuto(!auto);
  }

  const mb = (b: number) => (b / 1e6).toFixed(1);

  onMount(() => {
    const un = listen<{ received: number; total: number | null }>("reko:update-progress", (e) => {
      received = e.payload.received;
      total = e.payload.total;
    });
    (async () => {
      version = await api.appVersion();
      auto = await api.updateAuto();
      if (initial) {
        info = initial;
        phase = "available";
      } else await check();
    })();
    return () => {
      un.then((f) => f());
    };
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && phase !== "installing" && onClose()}>
  <div class="dialog" role="dialog" aria-label="Updates">
    <header>
      <h2>Updates</h2>
      <button class="btn ghost icon" disabled={phase === "installing"} onclick={onClose}><Icon name="close" size={14} /></button>
    </header>
    <div class="content">
      {#if phase === "checking"}
        <p class="line"><span class="spinner"></span> Checking for updates…</p>
      {:else if phase === "current"}
        <p class="line"><span class="ok"><Icon name="check" size={13} /></span> Reko {version} is the latest version.</p>
      {:else if phase === "available" && info}
        <p class="lead"><strong>Reko {info.version}</strong> is available. You have {info.current}.</p>
        {#if info.notes}<pre class="notes">{info.notes}</pre>{/if}
        {#if info.canInstall}
          <button class="btn primary wide" onclick={install}><Icon name="download" size={14} /> Install and restart</button>
        {:else}
          <p class="muted small">This copy was installed with your package manager, so it can't update itself. Download the new package from GitHub.</p>
          <button class="btn primary wide" onclick={() => api.openReleases()}>Open the download page</button>
        {/if}
      {:else if phase === "installing"}
        <p class="line">Downloading Reko {info?.version}…</p>
        <div class="bar"><i style="transform: scaleX({total ? received / total : 0.1})"></i></div>
        <p class="muted small tnum">{mb(received)}{total ? ` of ${mb(total)}` : ""} MB · Reko restarts when it's done</p>
      {:else if phase === "error"}
        <p class="line err"><Icon name="alert" size={14} /> {error}</p>
        <button class="btn" onclick={check}>Try again</button>
      {/if}

      <button class="srow" onclick={toggleAuto} disabled={phase === "installing"}>
        <span>Check for updates automatically</span>
        <span class="switch" class:on={auto}></span>
      </button>
      <p class="foot muted small">Updates come from GitHub and are checked against Reko's signing key before they're installed.</p>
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
    width: min(420px, calc(100vw - 40px));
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
    padding: 8px 18px 16px;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 4px 0 14px;
  }
  .err {
    color: var(--rec);
    align-items: flex-start;
  }
  .ok {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--ok) 18%, transparent);
    color: var(--ok);
  }
  .lead {
    margin: 4px 0 10px;
  }
  .notes {
    max-height: 180px;
    overflow: auto;
    margin: 0 0 12px;
    padding: 10px 12px;
    border-radius: var(--r);
    background: var(--field);
    box-shadow: inset 0 0 0 1px var(--line);
    font: 12px/1.5 var(--font);
    white-space: pre-wrap;
    color: var(--ink-2);
  }
  .wide {
    width: 100%;
    justify-content: center;
  }
  .bar {
    height: 4px;
    border-radius: 2px;
    background: var(--active);
    overflow: hidden;
  }
  .bar i {
    display: block;
    height: 100%;
    background: var(--ink);
    transform-origin: left;
    transition: transform 0.2s;
  }
  .small {
    font-size: 12px;
  }
  .srow {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-top: 16px;
    padding: 10px 0 0;
    border: 0;
    border-top: 1px solid var(--line);
    background: none;
    color: var(--ink);
    font: inherit;
    cursor: pointer;
  }
  .foot {
    margin: 8px 0 0;
  }
</style>
