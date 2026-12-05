<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api } from "../../lib/api";
  import type { TakeSummary } from "../../lib/rehearsal";
  import { formatDuration } from "../../lib/script";
  import Icon from "../../lib/Icon.svelte";

  let { scriptId, title, onClose }: { scriptId: string; title: string; onClose: () => void } = $props();

  let takes = $state<TakeSummary[]>([]);
  let selectedId = $state<string | null>(null);
  let recError = $state("");
  let loaded = $state(false);
  let hover = $state<number | null>(null);

  const sel = $derived(takes.find((t) => t.id === selectedId) ?? takes[0]);
  const modeName = { constant: "Constant", voice: "Voice", sound: "Sound" } as const;

  async function refresh() {
    takes = await api.listRehearsals(scriptId);
    loaded = true;
    if (selectedId && !takes.some((t) => t.id === selectedId)) selectedId = null;
  }

  async function remove(id: string) {
    await api.deleteRehearsal(id);
    await refresh();
  }

  function when(ms: number) {
    const d = new Date(ms);
    const today = new Date();
    const time = d.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
    if (d.toDateString() === today.toDateString()) return `Today, ${time}`;
    return `${d.toLocaleDateString(undefined, { month: "short", day: "numeric" })}, ${time}`;
  }

  const pct = (t: TakeSummary) => Math.round((t.wordsRead / Math.max(1, t.totalWords)) * 100);

  /** How this take's pace sits against the target, in plain words. */
  function paceNote(t: TakeSummary) {
    if (t.mode === "constant") return "Scroll speed, not your speaking pace";
    const d = t.wpm - t.targetWpm;
    if (Math.abs(d) <= 10) return `On your ${t.targetWpm} wpm target`;
    return d > 0 ? `${d} wpm faster than your target` : `${-d} wpm slower than your target`;
  }

  // ---- pace chart ----------------------------------------------------------
  const W = 520;
  const H = 150;
  const PAD = { l: 34, r: 12, t: 12, b: 22 };

  const chart = $derived.by(() => {
    if (!sel || sel.mode === "constant" || sel.pace.length < 2) return null;
    const vals = sel.pace;
    const hi = Math.max(sel.targetWpm, ...vals);
    const top = Math.ceil((hi * 1.15) / 50) * 50;
    const x = (i: number) => PAD.l + (i / (vals.length - 1)) * (W - PAD.l - PAD.r);
    const y = (v: number) => PAD.t + (1 - v / top) * (H - PAD.t - PAD.b);
    const path = vals.map((v, i) => `${i ? "L" : "M"}${x(i).toFixed(1)},${y(v).toFixed(1)}`).join(" ");
    const ticks = [0, top / 2, top];
    const totalSec = vals.length * sel.paceStep;
    const xLabels = [0, Math.floor((vals.length - 1) / 2), vals.length - 1].map((i) => ({
      x: x(i),
      label: formatDuration((i + 1) * sel.paceStep),
    }));
    return { vals, x, y, path, ticks, top, totalSec, xLabels };
  });

  function onChartMove(e: PointerEvent) {
    if (!chart) return;
    const svg = e.currentTarget as SVGSVGElement;
    const r = svg.getBoundingClientRect();
    const px = ((e.clientX - r.left) / r.width) * W;
    const i = Math.round(((px - PAD.l) / (W - PAD.l - PAD.r)) * (chart.vals.length - 1));
    hover = Math.max(0, Math.min(chart.vals.length - 1, i));
  }

  onMount(() => {
    refresh();
    const un = listen<string>("reko:rehearsal-saved", (e) => e.payload === scriptId && refresh());
    return () => {
      un.then((f) => f());
    };
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && onClose()}>
  <div class="dialog" role="dialog" aria-label="Rehearsals">
    <header>
      <div>
        <h2>Rehearsals</h2>
        <p class="sub">{title || "Untitled script"}</p>
      </div>
      <button class="btn ghost icon" onclick={onClose}><Icon name="close" size={14} /></button>
    </header>

    {#if !loaded}
      <div class="empty"></div>
    {:else if !takes.length}
      <div class="empty">
        <p>No rehearsals yet.</p>
        <p class="muted">Run through the script in the prompter. Each take is recorded here, with your pace and any passages you skipped. Voice mode measures your actual speaking pace.</p>
      </div>
    {:else}
      <div class="body">
        <ul class="takes">
          {#each takes as t (t.id)}
            <li>
              <button class="take" class:on={t.id === sel?.id} onclick={() => (selectedId = t.id!)}>
                <span class="when">{when(t.started!)}</span>
                <span class="meta tnum">{formatDuration(t.activeMs / 1000)} · {modeName[t.mode]}{#if t.recording}<span class="recmark" title="Recorded on camera"></span>{/if}</span>
              </button>
            </li>
          {/each}
        </ul>

        {#if sel}
          <section class="detail">
            <div class="tiles">
              <div class="tile">
                <span class="label">Time</span>
                <span class="value tnum">{formatDuration(sel.activeMs / 1000)}</span>
                <span class="note">{sel.finished ? "Read to the end" : "Stopped before the end"}</span>
              </div>
              <div class="tile">
                <span class="label">{sel.mode === "constant" ? "Scroll pace" : "Pace"}</span>
                <span class="value tnum">{sel.wpm}<small> wpm</small></span>
                <span class="note">{paceNote(sel)}</span>
              </div>
              <div class="tile">
                <span class="label">Covered</span>
                <span class="value tnum">{pct(sel)}<small>%</small></span>
                <span class="note tnum">{sel.wordsRead} of {sel.totalWords} words</span>
              </div>
            </div>

            {#if chart}
              <figure class="chart">
                <figcaption>Pace over the take <span class="muted">· words per minute, every {sel.paceStep} s</span></figcaption>
                <svg
                  viewBox="0 0 {W} {H}"
                  role="img"
                  aria-label="Pace over time, between {Math.min(...chart.vals)} and {Math.max(...chart.vals)} words per minute"
                  onpointermove={onChartMove}
                  onpointerleave={() => (hover = null)}
                >
                  {#each chart.ticks as v}
                    <line class="grid" x1={PAD.l} x2={W - PAD.r} y1={chart.y(v)} y2={chart.y(v)} />
                    <text class="axis" x={PAD.l - 6} y={chart.y(v) + 3.5} text-anchor="end">{Math.round(v)}</text>
                  {/each}
                  {#each chart.xLabels as l}
                    <text class="axis" x={l.x} y={H - 5} text-anchor="middle">{l.label}</text>
                  {/each}
                  {#if sel.mode !== "constant"}
                    <line class="target" x1={PAD.l} x2={W - PAD.r} y1={chart.y(sel.targetWpm)} y2={chart.y(sel.targetWpm)} />
                    <text class="target-label" x={W - PAD.r} y={chart.y(sel.targetWpm) - 5} text-anchor="end">Target {sel.targetWpm}</text>
                  {/if}
                  <path class="line" d={chart.path} />
                  {#if hover !== null}
                    <line class="cross" x1={chart.x(hover)} x2={chart.x(hover)} y1={PAD.t} y2={H - PAD.b} />
                    <circle class="dot" cx={chart.x(hover)} cy={chart.y(chart.vals[hover])} r="4" />
                  {/if}
                  <rect x={PAD.l} y={PAD.t} width={W - PAD.l - PAD.r} height={H - PAD.t - PAD.b} fill="transparent" />
                </svg>
                {#if hover !== null}
                  <div class="tip tnum" style:left="{(chart.x(hover) / W) * 100}%">
                    <b>{chart.vals[hover]} wpm</b>
                    <span>{formatDuration(hover * sel.paceStep)}–{formatDuration((hover + 1) * sel.paceStep)}</span>
                  </div>
                {/if}
              </figure>
            {:else}
              <p class="muted small">
                {sel.mode === "constant"
                  ? "Your speaking pace is charted for voice and sound mode takes. In constant mode the prompter sets the pace."
                  : "The pace chart appears for takes longer than 30 seconds."}
              </p>
            {/if}

            <div class="section">
              <h3>Skipped</h3>
              {#if sel.skipped.length}
                <ul class="skipped">
                  {#each sel.skipped as s}
                    <li><span class="count tnum">{s.to - s.from + 1} words</span> “{s.text}”</li>
                  {/each}
                </ul>
              {:else}
                <p class="muted small">Nothing skipped.</p>
              {/if}
              {#if sel.backJumps}
                <p class="muted small">Went back {sel.backJumps === 1 ? "once" : `${sel.backJumps} times`}.</p>
              {/if}
            </div>

            {#if sel.recording}
              <div class="recording">
                <span class="recmark"></span>
                <span class="rname" title={sel.recording}>{sel.recording.split(/[\\/]/).pop()}</span>
                <button class="btn" onclick={() => sel?.recording && api.openPath(sel.recording).catch((e) => (recError = String(e)))}><Icon name="play" size={12} /> Play</button>
                <button class="btn ghost" onclick={() => sel?.recording && api.revealPath(sel.recording)}><Icon name="folder" size={14} /> Show in folder</button>
              </div>
              {#if recError}<p class="muted small">{recError}</p>{/if}
            {/if}

            <div class="actions">
              <button class="btn ghost" onclick={() => remove(sel.id!)}><Icon name="trash" size={14} /> Delete take</button>
            </div>
          </section>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .recmark {
    display: inline-block;
    width: 7px;
    height: 7px;
    margin-left: 6px;
    border-radius: 50%;
    background: var(--rec);
    vertical-align: 1px;
  }
  .recording {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 14px;
    padding: 10px 12px;
    border-radius: var(--r);
    background: var(--raised);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .recording .recmark {
    margin: 0;
    flex: none;
  }
  .rname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink-2);
  }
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
    width: min(820px, calc(100vw - 40px));
    height: min(560px, calc(100vh - 60px));
    display: flex;
    flex-direction: column;
    border-radius: 12px;
    background: var(--panel);
    box-shadow: var(--dialog-shadow);
    animation: enter 0.16s var(--ease);
    overflow: hidden;
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    padding: 14px 12px 10px 18px;
    border-bottom: 1px solid var(--line);
  }
  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  .sub {
    margin: 2px 0 0;
    color: var(--ink-3);
    font-size: 12px;
  }
  .empty {
    flex: 1;
    display: grid;
    place-content: center;
    text-align: center;
    padding: 30px 60px;
    gap: 4px;
  }
  .empty p {
    margin: 0;
  }
  .muted {
    color: var(--ink-3);
  }
  .small {
    font-size: 12px;
    margin: 4px 0;
  }
  .body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 200px 1fr;
  }
  .takes {
    list-style: none;
    margin: 0;
    padding: 8px;
    overflow-y: auto;
    border-right: 1px solid var(--line);
  }
  .take {
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 1px;
    padding: 7px 10px;
    border: 0;
    border-radius: var(--r);
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .take:hover {
    background: var(--hover);
  }
  .take.on {
    background: var(--active);
  }
  .when {
    font-weight: 500;
  }
  .meta {
    font-size: 12px;
    color: var(--ink-3);
  }
  .detail {
    overflow-y: auto;
    padding: 16px 18px;
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 10px;
  }
  .tile {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 10px 12px;
    border-radius: var(--r);
    background: var(--field);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .label {
    font-size: 11px;
    color: var(--ink-3);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }
  .value {
    font-size: 22px;
    font-weight: 600;
  }
  .value small {
    font-size: 13px;
    font-weight: 500;
    color: var(--ink-2);
  }
  .note {
    font-size: 12px;
    color: var(--ink-2);
  }
  .chart {
    position: relative;
    margin: 16px 0 0;
  }
  figcaption {
    font-weight: 500;
    margin-bottom: 6px;
  }
  svg {
    display: block;
    width: 100%;
    height: auto;
    overflow: visible;
  }
  .grid {
    stroke: var(--line);
    stroke-width: 1;
  }
  .axis {
    fill: var(--ink-3);
    font-size: 10px;
    font-variant-numeric: tabular-nums;
  }
  .target {
    stroke: var(--ink-3);
    stroke-width: 1;
    stroke-dasharray: 4 4;
  }
  .target-label {
    fill: var(--ink-3);
    font-size: 10px;
  }
  .line {
    fill: none;
    stroke: var(--warn);
    stroke-width: 2;
    stroke-linejoin: round;
    stroke-linecap: round;
  }
  .cross {
    stroke: var(--ink-3);
    stroke-width: 1;
  }
  .dot {
    fill: var(--warn);
    stroke: var(--panel);
    stroke-width: 2;
  }
  .tip {
    position: absolute;
    top: 22px;
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    padding: 5px 8px;
    border-radius: 6px;
    background: var(--raised);
    box-shadow: 0 2px 8px rgb(0 0 0 / 0.35), inset 0 0 0 1px var(--line);
    font-size: 12px;
    white-space: nowrap;
    pointer-events: none;
  }
  .tip span {
    color: var(--ink-3);
  }
  .section {
    margin-top: 16px;
  }
  h3 {
    margin: 0 0 6px;
    font-size: 13px;
    font-weight: 600;
  }
  .skipped {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }
  .skipped li {
    padding: 7px 10px;
    border-radius: var(--r);
    background: var(--field);
    color: var(--ink-2);
    line-height: 1.4;
  }
  .count {
    display: inline-block;
    margin-right: 6px;
    font-size: 11px;
    color: var(--ink-3);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    margin-top: 16px;
  }
</style>
