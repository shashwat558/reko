<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api, type AiDone, type AiKeyStatus, type AiModel } from "../../lib/api";
  import { spokenWordCount, formatDuration } from "../../lib/script";
  import { settings, update } from "../../lib/settings.svelte";
  import Icon from "../../lib/Icon.svelte";

  let {
    body,
    selStart,
    selEnd,
    onApply,
    onClose,
  }: {
    body: string;
    selStart: number;
    selEnd: number;
    onApply: (next: string, label: string) => void;
    onClose: () => void;
  } = $props();

  type View = "loading" | "setup" | "tasks" | "result";
  let view = $state<View>("loading");
  let key = $state<AiKeyStatus | null>(null);
  let models = $state<AiModel[]>([]);

  // setup
  let keyInput = $state("");
  let keyBusy = $state(false);
  let keyMsg = $state<{ ok: boolean; text: string } | null>(null);

  // tasks
  const TASKS = [
    { id: "spoken", name: "Make it sound spoken", desc: "Shorter sentences, everyday words, natural rhythm." },
    { id: "shorten", name: "Tighten", desc: "Cut filler and repetition, about a third shorter." },
    { id: "fit", name: "Fit to a time", desc: "Shorten or expand to fill a time slot." },
    { id: "simplify", name: "Simplify", desc: "Plain words, one idea per sentence." },
    { id: "fix", name: "Fix typos and grammar", desc: "Only corrections, no rewording." },
    { id: "mark", name: "Add sections, stress and pauses", desc: "Adds # headings, **bold** and [pause]." },
    { id: "draft", name: "Write from notes", desc: "Turns bullet points or an outline into a script." },
    { id: "custom", name: "Your own instruction", desc: "Tell Claude what to change." },
  ] as const;
  type TaskId = (typeof TASKS)[number]["id"];
  let task = $state<TaskId>("spoken");
  let instruction = $state("");
  let minutes = $state(2);

  // result
  let reqId = "";
  let output = $state("");
  let running = $state(false);
  let error = $state("");
  let done = $state<AiDone | null>(null);

  // A selection narrows the work to that part; the whole script goes along as context.
  const hasSel = $derived(selEnd > selStart && body.slice(selStart, selEnd).trim().length > 0);
  const target = $derived(hasSel ? body.slice(selStart, selEnd) : body);
  const targetWords = $derived(spokenWordCount(target));
  const fitWords = $derived(Math.max(10, Math.round(minutes * settings.wpm)));
  const outWords = $derived(spokenWordCount(output));
  const modelName = $derived(models.find((m) => m.id === settings.aiModel)?.name ?? settings.aiModel);
  const canRun = $derived(target.trim().length > 0 && (task !== "custom" || instruction.trim().length > 0));

  async function saveKey() {
    keyBusy = true;
    keyMsg = null;
    try {
      key = await api.aiSetKey(keyInput);
      keyInput = "";
      const msg = await api.aiTest(settings.aiModel);
      keyMsg = { ok: true, text: msg };
    } catch (e) {
      keyMsg = { ok: false, text: String(e) };
    }
    keyBusy = false;
  }

  async function testKey() {
    keyBusy = true;
    keyMsg = null;
    try {
      keyMsg = { ok: true, text: await api.aiTest(settings.aiModel) };
    } catch (e) {
      keyMsg = { ok: false, text: String(e) };
    }
    keyBusy = false;
  }

  async function removeKey() {
    await api.aiClearKey();
    key = await api.aiKeyStatus();
    keyMsg = null;
  }

  async function run() {
    if (!canRun) return;
    reqId = crypto.randomUUID();
    output = "";
    error = "";
    done = null;
    running = true;
    view = "result";
    try {
      await api.aiRun({
        id: reqId,
        task,
        text: target,
        context: hasSel ? body : null,
        instruction: task === "custom" ? instruction : null,
        targetWords: task === "fit" ? fitWords : null,
        model: settings.aiModel,
      });
    } catch (e) {
      error = String(e);
      running = false;
    }
  }

  function stop() {
    if (reqId) api.aiCancel(reqId);
    running = false;
  }

  /** Strip a stray code fence or quotes if the model adds them anyway. */
  function cleaned(s: string) {
    let t = s.trim();
    const fence = t.match(/^```[a-z]*\n([\s\S]*?)\n```$/);
    if (fence) t = fence[1].trim();
    return t;
  }

  function apply() {
    const next = cleaned(output);
    if (!next) return;
    const label = TASKS.find((t) => t.id === task)?.name ?? "Rewrite";
    if (hasSel) {
      // Keep the selection's surrounding whitespace.
      const sel = body.slice(selStart, selEnd);
      const lead = sel.match(/^\s*/)![0];
      const trail = sel.match(/\s*$/)![0];
      onApply(body.slice(0, selStart) + lead + next + trail + body.slice(selEnd), label);
    } else {
      onApply(next, label);
    }
  }

  onMount(() => {
    (async () => {
      models = await api.aiModels();
      key = await api.aiKeyStatus();
      view = key.set ? "tasks" : "setup";
    })();
    const uns = [
      listen<{ id: string; text: string }>("reko:ai-delta", (e) => {
        if (e.payload.id === reqId) output += e.payload.text;
      }),
      listen<AiDone>("reko:ai-done", (e) => {
        if (e.payload.id !== reqId) return;
        done = e.payload;
        running = false;
        if (e.payload.stopReason === "refusal") error = "Claude declined to rewrite this text.";
        else if (e.payload.stopReason === "max_tokens") error = "The result was cut off because it got too long.";
      }),
      listen<{ id: string; message: string }>("reko:ai-error", (e) => {
        if (e.payload.id !== reqId) return;
        error = e.payload.message;
        running = false;
      }),
    ];
    return () => {
      if (running && reqId) api.aiCancel(reqId);
      uns.forEach((u) => u.then((f) => f()));
    };
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && !running && onClose()}>
  <div class="dialog" role="dialog" aria-label="Rewrite with Claude">
    <header>
      {#if view === "result" || (view === "setup" && key?.set)}
        <button class="btn ghost icon" title="Back" disabled={running} onclick={() => (view = "tasks")}><Icon name="back" size={15} /></button>
      {/if}
      <h2>{view === "setup" ? "AI settings" : "Rewrite with Claude"}</h2>
      <span class="grow"></span>
      {#if view === "tasks"}
        <button class="btn ghost icon" title="AI settings" onclick={() => (view = "setup")}><Icon name="settings" size={15} /></button>
      {/if}
      <button class="btn ghost icon" title="Close" onclick={() => { stop(); onClose(); }}><Icon name="close" size={14} /></button>
    </header>

    {#if view === "loading"}
      <div class="content"></div>
    {:else if view === "setup"}
      <div class="content">
        <p class="lead">
          Reko uses your own Anthropic API key. You pay Anthropic directly for what you use; a rewrite of a typical script costs a few cents.
        </p>
        <ol class="steps">
          <li>Sign in at <b>console.anthropic.com</b> and add some credit.</li>
          <li>Under <b>API keys</b>, create a key and paste it below.</li>
        </ol>

        <label class="field">
          <span>API key</span>
          {#if key?.set}
            <div class="saved">
              <Icon name="key" size={14} />
              <span class="tnum">Saved, ending in …{key.hint}</span>
              <span class="where">{key.storage === "keychain" ? "in your system keychain" : "in a private file (no keychain found)"}</span>
              <span class="grow"></span>
              <button class="btn ghost" onclick={removeKey}>Remove</button>
            </div>
          {/if}
          <div class="keyrow">
            <input
              type="password"
              placeholder={key?.set ? "Paste a new key to replace it" : "sk-ant-…"}
              bind:value={keyInput}
              autocomplete="off"
              spellcheck="false"
              onkeydown={(e) => e.key === "Enter" && keyInput.trim() && saveKey()}
            />
            <button class="btn primary" disabled={!keyInput.trim() || keyBusy} onclick={saveKey}>Save</button>
          </div>
        </label>

        <label class="field">
          <span>Model</span>
          <div class="models">
            {#each models as m}
              <button class="model" class:on={settings.aiModel === m.id} onclick={() => update({ aiModel: m.id })}>
                <b>{m.name}</b>
                <span>{m.note}</span>
              </button>
            {/each}
          </div>
        </label>

        {#if keyMsg}
          <p class="msg" class:ok={keyMsg.ok}>{keyMsg.text}</p>
        {/if}

        <p class="privacy">
          Your key stays on this computer. Script text goes to Anthropic only when you run a rewrite, and nowhere else.
        </p>

        <div class="actions">
          {#if key?.set}
            <button class="btn" disabled={keyBusy} onclick={testKey}>{keyBusy ? "Checking…" : "Test connection"}</button>
            <button class="btn primary" onclick={() => (view = "tasks")}>Done</button>
          {/if}
        </div>
      </div>
    {:else if view === "tasks"}
      <div class="content">
        <p class="scope">
          {#if hasSel}
            Working on the <b>selected text</b> <span class="tnum">({targetWords} words)</span>
          {:else}
            Working on the <b>whole script</b> <span class="tnum">({targetWords} words)</span>. Select text in the editor first to change just that part.
          {/if}
        </p>
        <div class="tasks">
          {#each TASKS as t}
            <button class="task" class:on={task === t.id} onclick={() => (task = t.id)}>
              <b>{t.name}</b>
              <span>{t.desc}</span>
            </button>
          {/each}
        </div>
        {#if task === "fit"}
          <div class="extra">
            <label class="inline">
              Length
              <input type="number" min="0.25" max="120" step="0.25" bind:value={minutes} />
              minutes
            </label>
            <span class="muted tnum">≈ {fitWords} words at {settings.wpm} wpm · now {formatDuration((targetWords / settings.wpm) * 60)}</span>
          </div>
        {:else if task === "custom"}
          <textarea
            class="instruction"
            rows="3"
            placeholder="For example: make it warmer and more personal, and open with a question"
            bind:value={instruction}
          ></textarea>
        {/if}
        <div class="actions">
          <span class="muted small">Uses {modelName} with your API key</span>
          <span class="grow"></span>
          <button class="btn primary" disabled={!canRun} onclick={run}>Rewrite</button>
        </div>
      </div>
    {:else}
      <div class="content result">
        <div class="out" class:waiting={running && !output}>
          {#if output}
            <pre>{output}</pre>
          {:else if running}
            <div class="thinking"><span class="spinner"></span> Claude is working on it…</div>
          {/if}
        </div>
        {#if error}<p class="msg">{error}</p>{/if}
        <div class="actions">
          <span class="muted small tnum">
            {#if output}{targetWords} → {outWords} words · ≈ {formatDuration((outWords / settings.wpm) * 60)}{/if}
          </span>
          <span class="grow"></span>
          {#if running}
            <button class="btn" onclick={stop}>Stop</button>
          {:else}
            <button class="btn" onclick={run}>Try again</button>
            <button class="btn primary" disabled={!output.trim() || done?.stopReason === "refusal"} onclick={apply}>
              {hasSel ? "Replace selection" : "Replace script"}
            </button>
          {/if}
        </div>
      </div>
    {/if}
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
    width: min(620px, calc(100vw - 40px));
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
    gap: 4px;
    padding: 10px 12px 6px 18px;
  }
  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  .grow {
    flex: 1;
  }
  .content {
    overflow-y: auto;
    padding: 6px 18px 18px;
  }
  .lead,
  .scope {
    margin: 0 0 10px;
    color: var(--ink-2);
  }
  .steps {
    margin: 0 0 14px;
    padding-left: 20px;
    color: var(--ink-2);
  }
  .field {
    display: grid;
    gap: 6px;
    margin-bottom: 14px;
  }
  .field > span {
    font-weight: 500;
  }
  .keyrow {
    display: flex;
    gap: 8px;
  }
  .keyrow input {
    flex: 1;
    margin: 0;
    min-width: 0;
  }
  input,
  textarea {
    font: inherit;
    color: inherit;
    padding: 7px 10px;
    border: 0;
    border-radius: var(--r);
    background: var(--field);
    box-shadow: inset 0 0 0 1px var(--line);
    outline: none;
  }
  input:focus,
  textarea:focus {
    box-shadow: inset 0 0 0 1px var(--focus);
  }
  .saved {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 4px 4px 10px;
    border-radius: var(--r);
    background: var(--field);
  }
  .where {
    color: var(--ink-3);
    font-size: 12px;
  }
  .models,
  .tasks {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(170px, 1fr));
    gap: 8px;
  }
  .model,
  .task {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: 9px 11px;
    border: 0;
    border-radius: var(--r);
    background: var(--field);
    box-shadow: inset 0 0 0 1px var(--line);
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .model:hover,
  .task:hover {
    background: var(--hover);
  }
  .model.on,
  .task.on {
    box-shadow: inset 0 0 0 1.5px var(--ink-2);
    background: var(--active);
  }
  .model span,
  .task span {
    font-size: 12px;
    color: var(--ink-3);
    line-height: 1.35;
  }
  .extra {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 12px;
  }
  .inline {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .inline input {
    width: 76px;
  }
  .instruction {
    width: 100%;
    margin-top: 12px;
    resize: vertical;
    box-sizing: border-box;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 16px;
  }
  .muted {
    color: var(--ink-3);
  }
  .small {
    font-size: 12px;
  }
  .msg {
    margin: 10px 0 0;
    font-size: 12px;
    color: var(--rec);
  }
  .msg.ok {
    color: var(--ok);
  }
  .privacy {
    margin: 4px 0 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .result .out {
    height: min(340px, 50vh);
    overflow-y: auto;
    padding: 12px 14px;
    border-radius: var(--r);
    background: var(--field);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .out pre {
    margin: 0;
    font: inherit;
    line-height: 1.55;
    white-space: pre-wrap;
    word-wrap: break-word;
    user-select: text;
    -webkit-user-select: text;
  }
  .thinking {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--ink-3);
  }
</style>
