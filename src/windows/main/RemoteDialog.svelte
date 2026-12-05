<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api, type RemoteInfo } from "../../lib/api";
  import Icon from "../../lib/Icon.svelte";

  let { onClose }: { onClose: () => void } = $props();

  let info = $state<RemoteInfo | null>(null);
  let busy = $state(false);
  let error = $state("");
  let copied = $state(false);

  async function start() {
    busy = true;
    error = "";
    try {
      info = await api.remoteStart();
    } catch (e) {
      error = String(e);
    }
    busy = false;
  }

  async function stop() {
    await api.remoteStop();
    info = await api.remoteInfo();
  }

  async function copy() {
    if (!info?.url) return;
    await navigator.clipboard.writeText(info.url);
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }

  onMount(() => {
    (async () => {
      info = await api.remoteInfo();
      if (!info.running) await start();
    })();
    const un = listen<number>("reko:remote-clients", (e) => {
      if (info) info = { ...info, clients: e.payload };
    });
    return () => {
      un.then((f) => f());
    };
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && onClose()}>
  <div class="dialog" role="dialog" aria-label="Phone remote">
    <header>
      <h2>Phone remote</h2>
      <button class="btn ghost icon" onclick={onClose}><Icon name="close" size={14} /></button>
    </header>
    <div class="content">
      {#if info?.running && info.qrSvg}
        <div class="qr">{@html info.qrSvg}</div>
        <p class="lead">Scan with your phone's camera. It opens a remote in the browser, with no app to install.</p>
        <div class="url">
          <code>{info.url}</code>
          <button class="btn ghost icon" title="Copy link" onclick={copy}><Icon name={copied ? "check" : "copy"} size={14} /></button>
        </div>
        <div class="status">
          <span class="dot" class:on={info.clients > 0}></span>
          {info.clients === 0 ? "Waiting for a phone…" : info.clients === 1 ? "1 phone connected" : `${info.clients} phones connected`}
        </div>
        <ul class="notes">
          <li>Your phone must be on the same Wi-Fi as this computer.</li>
          <li>The link has a private code, so only people who scan it can connect.</li>
          <li>The phone shows your script in step with the prompter. Tap a line to jump there.</li>
        </ul>
        <div class="actions">
          <button class="btn" onclick={stop}>Stop remote</button>
          <button class="btn primary" onclick={onClose}>Done</button>
        </div>
      {:else if busy}
        <div class="center"><div class="spinner"></div></div>
      {:else}
        <p class="lead">The remote is off.</p>
        {#if error}<p class="err">{error}</p>{/if}
        <div class="actions"><button class="btn primary" onclick={start}>Start remote</button></div>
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
    padding: 8px 18px 18px;
  }
  .qr {
    width: 220px;
    height: 220px;
    margin: 4px auto 12px;
    border-radius: 10px;
    overflow: hidden;
    background: #fff;
  }
  .qr :global(svg) {
    display: block;
    width: 100%;
    height: 100%;
  }
  .lead {
    margin: 0 0 10px;
    text-align: center;
    color: var(--ink-2);
  }
  .url {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 4px 4px 10px;
    border-radius: var(--r);
    background: var(--field);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .url code {
    flex: 1;
    font: 12px ui-monospace, "Ubuntu Mono", monospace;
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    user-select: text;
    -webkit-user-select: text;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 12px 0 4px;
    font-weight: 500;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--ink-3);
  }
  .dot.on {
    background: var(--ok);
  }
  .notes {
    margin: 8px 0 0;
    padding-left: 18px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .notes li + li {
    margin-top: 3px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 16px;
  }
  .center {
    display: grid;
    place-items: center;
    padding: 40px;
  }
  .err {
    color: var(--rec);
    font-size: 12px;
  }
</style>
