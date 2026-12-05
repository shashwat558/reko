<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api, type InputDevice, type ModelInfo } from "../../lib/api";
  import { settings, update, type PrompterSettings } from "../../lib/settings.svelte";
  import Icon from "../../lib/Icon.svelte";

  let models = $state<ModelInfo[]>([]);
  let inputs = $state<InputDevice[]>([]);
  let downloading = $state<string | null>(null);
  let progress = $state({ received: 0, total: 0, stage: "download" });
  let error = $state("");

  const model = $derived(models.find((m) => m.id === settings.voiceModel));
  const pct = $derived(progress.total ? Math.round((progress.received / progress.total) * 100) : 0);

  const modes: [PrompterSettings["mode"], string, string][] = [
    ["constant", "Constant", "Scrolls at a fixed speed"],
    ["voice", "Voice", "Follows the words you say"],
    ["sound", "Sound", "Moves while you talk, any language"],
  ];

  async function download() {
    if (!model) return;
    error = "";
    downloading = model.id;
    progress = { received: 0, total: model.sizeMb * 1024 * 1024, stage: "download" };
    try {
      models = await api.installModel(model.id);
    } catch (e) {
      const msg = String(e);
      if (!msg.includes("cancelled")) error = `Download failed: ${msg}`;
    } finally {
      downloading = null;
    }
  }

  async function remove() {
    if (!model) return;
    models = await api.removeModel(model.id);
  }

  function toggle(key: "voiceCommands" | "highlightWord" | "showHeard") {
    update({ [key]: !settings[key] });
  }

  onMount(() => {
    api.listModels().then((m) => (models = m));
    api.listInputs().then((i) => (inputs = i));
    const un = listen<{ id: string; received: number; total: number; stage: string }>("reko:model-progress", (e) => {
      if (e.payload.id === downloading) progress = e.payload;
    });
    return () => {
      un.then((f) => f());
    };
  });
</script>

<section>
  <h3>Scroll mode</h3>
  <div class="modes">
    {#each modes as [id, label, desc] (id)}
      <button class="mode" class:active={settings.mode === id} onclick={() => update({ mode: id })}>
        <Icon name={id === "voice" ? "mic" : id === "sound" ? "speaker" : "speed"} size={15} />
        <span class="ml">{label}</span>
        <span class="md">{desc}</span>
      </button>
    {/each}
  </div>

  {#if settings.mode === "voice"}
    <div class="field">
      <span class="flabel">Language</span>
      <div class="select">
        <select value={settings.voiceModel} onchange={(e) => update({ voiceModel: e.currentTarget.value })}>
          {#each models as m (m.id)}
            <option value={m.id}>{m.label}{m.installed ? "" : ` · ${m.sizeMb} MB`}</option>
          {/each}
        </select>
        <Icon name="chevron" size={14} />
      </div>
    </div>
    {#if model}
      {#if downloading === model.id}
        <div class="dl">
          <div class="track"><div style:width="{progress.stage === 'unpack' ? 100 : pct}%"></div></div>
          <span class="tnum">{progress.stage === "unpack" ? "Unpacking…" : `${pct}%`}</span>
          <button class="btn ghost icon" title="Cancel" onclick={() => api.cancelDownload()}><Icon name="close" size={13} /></button>
        </div>
      {:else if !model.installed}
        <button class="btn primary wide" disabled={!!downloading} onclick={download}>
          <Icon name="download" size={14} /> Download {model.label.length > 18 ? "language" : model.label} · {model.sizeMb} MB
        </button>
        <p class="note">Recognition runs on this computer. The model downloads once and works offline.</p>
      {:else}
        <p class="note ok"><Icon name="check" size={12} /> Ready, works offline · <button class="link" onclick={remove}>Remove</button></p>
      {/if}
      <p class="credit">{model.credit}</p>
    {/if}
    {#if error}<p class="err">{error}</p>{/if}
  {/if}

  {#if settings.mode !== "constant"}
    <div class="field">
      <span class="flabel">Microphone</span>
      <div class="select">
        <select value={settings.micDevice} onchange={(e) => update({ micDevice: e.currentTarget.value })}>
          <option value="">System default</option>
          {#each inputs.filter((i) => !i.default) as d (d.id)}
            <option value={d.id}>{d.name}</option>
          {/each}
        </select>
        <Icon name="chevron" size={14} />
      </div>
    </div>
  {/if}

  {#if settings.mode === "voice"}
    <button class="srow" onclick={() => toggle("highlightWord")}>
      <span>Underline the current word</span><span class="switch" class:on={settings.highlightWord}></span>
    </button>
    <button class="srow" onclick={() => toggle("voiceCommands")}>
      <span class="text"><span>Voice commands</span><span class="desc">"go back", "go next", "go to the top"</span></span>
      <span class="switch" class:on={settings.voiceCommands}></span>
    </button>
    <button class="srow" onclick={() => toggle("showHeard")}>
      <span>Show what Reko hears</span><span class="switch" class:on={settings.showHeard}></span>
    </button>
  {/if}
</section>

<style>
  section {
    padding: 12px 0 14px;
    border-bottom: 1px solid var(--line);
  }
  h3 {
    margin: 0 0 8px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .modes {
    display: grid;
    gap: 4px;
    margin-bottom: 8px;
  }
  .mode {
    display: grid;
    grid-template-columns: 22px 1fr;
    grid-template-rows: auto auto;
    column-gap: 6px;
    align-items: center;
    padding: 7px 10px;
    border-radius: var(--r);
    text-align: left;
    color: var(--ink-2);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .mode :global(svg) {
    grid-row: span 2;
  }
  .mode:hover {
    background: var(--hover);
  }
  .mode.active {
    color: var(--ink);
    background: var(--active);
    box-shadow: inset 0 0 0 1px var(--line-strong);
  }
  .ml {
    font-weight: 600;
    font-size: 12.5px;
  }
  .md {
    font-size: 11.5px;
    color: var(--ink-3);
  }
  .field {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    min-height: 32px;
  }
  .flabel {
    color: var(--ink-2);
    font-size: 12px;
    flex: none;
  }
  .field .select {
    flex: 0 1 170px;
  }
  .wide {
    width: 100%;
    margin-top: 4px;
  }
  .dl {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 6px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .track {
    flex: 1;
    height: 4px;
    border-radius: 2px;
    background: var(--line-strong);
    overflow: hidden;
  }
  .track div {
    height: 100%;
    background: var(--ink);
    transition: width 0.15s;
  }
  .note {
    display: flex;
    align-items: center;
    gap: 4px;
    margin: 6px 0 0;
    font-size: 11.5px;
    color: var(--ink-3);
  }
  .note.ok {
    color: var(--ink-2);
  }
  .credit {
    margin: 2px 0 6px;
    font-size: 11px;
    color: var(--ink-3);
  }
  .link {
    text-decoration: underline;
    color: var(--ink-2);
  }
  .err {
    margin: 6px 0 0;
    font-size: 12px;
    color: var(--rec);
  }
  .srow {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    width: 100%;
    min-height: 32px;
    text-align: left;
    font-size: 12.5px;
  }
  .srow .text {
    display: flex;
    flex-direction: column;
  }
  .desc {
    font-size: 11.5px;
    color: var(--ink-3);
  }
</style>
