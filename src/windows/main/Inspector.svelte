<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api, type MonitorInfo } from "../../lib/api";
  import { settings, update, reset, FONTS, type PrompterSettings } from "../../lib/settings.svelte";
  import Slider from "../../lib/Slider.svelte";
  import Icon from "../../lib/Icon.svelte";
  import VoiceSection from "./VoiceSection.svelte";

  let { canStart, prompterOpen, onStart, onRecord }: { canStart: boolean; prompterOpen: boolean; onStart: () => void; onRecord: () => void } = $props();

  let monitors = $state<MonitorInfo[]>([]);
  let capture = $state<{ support: "full" | "partial" | "none"; enabled: boolean } | null>(null);
  let pads = $state<string[]>([]);
  let monitor = $state(0);

  const presets = [
    { name: "White on black", text: "#f5f5f5", bg: "#0b0b0b" },
    { name: "Black on white", text: "#111111", bg: "#fafafa" },
    { name: "Yellow on black", text: "#ffd84d", bg: "#0b0b0b" },
    { name: "Green on black", text: "#7dffa8", bg: "#0b0b0b" },
    { name: "White on blue", text: "#ffffff", bg: "#0f2a4a" },
  ];

  function toggle(key: keyof PrompterSettings) {
    update({ [key]: !settings[key] } as Partial<PrompterSettings>);
  }

  async function toggleCapture() {
    if (!capture || capture.support === "none") return;
    const enabled = !capture.enabled;
    await api.setCaptureProtection(enabled);
    capture = { ...capture, enabled };
  }

  async function toggleDock() {
    const on = !settings.dockTop;
    update({ dockTop: on });
    if (prompterOpen) await api.dockTop(on);
  }

  onMount(() => {
    api.captureInfo().then((c) => (capture = c));
    api.gamepads().then((p) => (pads = p));
    const un = listen<string[]>("reko:gamepads", (e) => (pads = e.payload));
    (async () => {
      monitors = await api.listMonitors();
      monitor = monitors.find((m) => m.primary)?.index ?? 0;
    })();
    return () => {
      un.then((f) => f());
    };
  });


</script>

{#snippet sw(label: string, key: keyof PrompterSettings, desc?: string)}
  <button class="srow" onclick={() => toggle(key)}>
    <span class="text"><span>{label}</span>{#if desc}<span class="desc">{desc}</span>{/if}</span>
    <span class="switch" class:on={settings[key] as boolean}></span>
  </button>
{/snippet}

<aside class="inspector">
  <div class="start">
    <button class="btn primary lg wide" disabled={!canStart} onclick={onStart}>
      <Icon name="play" size={14} />
      {prompterOpen ? "Show in prompter" : "Start prompter"}
    </button>
    <button class="btn lg recbtn" disabled={!canStart} onclick={onRecord} title="Record yourself on camera with the script (Ctrl+R)">
      <span class="dot"></span>
    </button>
  </div>

  <div class="scroll">
    <VoiceSection />

    <section>
      <h3>Scrolling</h3>
      <Slider label="Speed" value={settings.speed} min={0.25} max={20} step={0.25} format={(v) => v.toFixed(2).replace(/\.?0+$/, "")} onchange={(v) => update({ speed: v })} />
      <div class="field">
        <span class="flabel">Countdown</span>
        <div class="segmented">
          {#each [0, 3, 5, 10] as n (n)}
            <button class:active={settings.countdown === n} onclick={() => update({ countdown: n })}>{n ? `${n}s` : "Off"}</button>
          {/each}
        </div>
      </div>
      {@render sw("Stop at [pause]", "stopAtPause")}
      <Slider label="Jump distance" value={settings.jumpLines} min={1} max={10} format={(v) => `${v} lines`} onchange={(v) => update({ jumpLines: v })} />
      <Slider label="Your speaking pace" value={settings.wpm} min={80} max={240} step={5} format={(v) => `${v} wpm`} onchange={(v) => update({ wpm: v })} />
    </section>

    <section>
      <h3>Text</h3>
      <div class="field">
        <span class="flabel">Font</span>
        <div class="select">
          <select value={settings.font} onchange={(e) => update({ font: e.currentTarget.value as PrompterSettings["font"] })}>
            {#each Object.entries(FONTS) as [k, f] (k)}
              <option value={k}>{f.label}</option>
            {/each}
          </select>
          <Icon name="chevron" size={14} />
        </div>
      </div>
      <Slider label="Size" value={settings.fontSize} min={16} max={140} format={(v) => `${v}px`} onchange={(v) => update({ fontSize: v })} />
      <Slider label="Weight" value={settings.weight} min={300} max={900} step={50} format={(v) => (v < 450 ? "Regular" : v < 550 ? "Medium" : v < 650 ? "Semibold" : v < 750 ? "Bold" : "Heavy")} onchange={(v) => update({ weight: v })} />
      <Slider label="Line spacing" value={settings.lineHeight} min={1} max={2.2} step={0.05} format={(v) => v.toFixed(2)} onchange={(v) => update({ lineHeight: v })} />
      <Slider label="Side margins" value={settings.margin} min={0} max={25} format={(v) => `${v}%`} onchange={(v) => update({ margin: v })} />
      <div class="field">
        <span class="flabel">Align</span>
        <div class="segmented">
          <button class:active={settings.align === "left"} onclick={() => update({ align: "left" })}>Left</button>
          <button class:active={settings.align === "center"} onclick={() => update({ align: "center" })}>Center</button>
        </div>
      </div>
    </section>

    <section>
      <h3>Colors</h3>
      <div class="swatches">
        {#each presets as p (p.name)}
          <button
            class="swatch"
            class:active={settings.textColor === p.text && settings.bgColor === p.bg}
            title={p.name}
            style:background={p.bg}
            style:color={p.text}
            onclick={() => update({ textColor: p.text, bgColor: p.bg })}>Aa</button>
        {/each}
      </div>
      <div class="colors">
        <label class="color"><input type="color" value={settings.textColor} oninput={(e) => update({ textColor: e.currentTarget.value })} />Text</label>
        <label class="color"><input type="color" value={settings.bgColor} oninput={(e) => update({ bgColor: e.currentTarget.value })} />Background</label>
      </div>
      <Slider label="Background opacity" value={Math.round(settings.bgOpacity * 100)} min={0} max={100} format={(v) => `${v}%`} onchange={(v) => update({ bgOpacity: v / 100 })} />
    </section>

    <section>
      <h3>Reading line</h3>
      {@render sw("Show reading line", "readingLine")}
      <Slider label="Position" value={Math.round(settings.readingLinePos * 100)} min={5} max={80} format={(v) => `${v}% from top`} onchange={(v) => update({ readingLinePos: v / 100 })} />
      {@render sw("Dim text you've read", "dimRead")}
      {@render sw("Show time left", "showProgress")}
    </section>

    <section>
      <h3>Mirror</h3>
      {@render sw("Flip horizontally", "mirrorX", "For beam-splitter glass rigs")}
      {@render sw("Flip vertically", "mirrorY")}
    </section>

    <section>
      <h3>Display</h3>
      {#if monitors.length > 1}
        <div class="field">
          <span class="flabel">Screen</span>
          <div class="select">
            <select bind:value={monitor}>
              {#each monitors as m (m.index)}
                <option value={m.index}>{m.name}{m.primary ? " (main)" : ""} · {Math.round(m.width)}×{Math.round(m.height)}</option>
              {/each}
            </select>
            <Icon name="chevron" size={14} />
          </div>
        </div>
      {/if}
      <div class="btn-row">
        {#if monitors.length > 1}
          <button class="btn" disabled={!prompterOpen} onclick={() => api.prompterToMonitor(monitor, false)}>Move there</button>
        {/if}
        <button class="btn" disabled={!prompterOpen} onclick={() => api.prompterToMonitor(monitor, true)}><Icon name="fullscreen" size={13} /> Fill screen</button>
        <button class="btn" disabled={!prompterOpen} onclick={() => api.snapToCamera()}><Icon name="target" size={13} /> Under camera</button>
      </div>
      {#if !prompterOpen}<p class="note">Start the prompter to place it.</p>{/if}
      <button class="srow" onclick={toggleDock}>
        <span class="text"><span>Dock to the top edge</span><span class="desc">Flush under the camera. On MacBooks it wraps around the notch.</span></span>
        <span class="switch" class:on={settings.dockTop}></span>
      </button>
    </section>

    <section>
      <h3>Screen sharing</h3>
      {#if capture}
        <button class="srow" disabled={capture.support === "none"} onclick={toggleCapture}>
          <span class="text"><span>Hide from screen sharing</span>
            <span class="desc">
              {#if capture.support === "full"}Zoom, Teams, Meet, OBS and recordings won't show the prompter.
              {:else if capture.support === "partial"}Works with most apps. On macOS 15 and later some apps can still capture it, so share a single window to be safe.
              {:else}Linux can't hide one window from screen capture. Share a single window or another screen instead, or hide the prompter with your shortcut.{/if}
            </span>
          </span>
          <span class="switch" class:on={capture.enabled && capture.support !== "none"}></span>
        </button>
      {/if}
    </section>

    <section>
      <h3>Controllers</h3>
      <p class="note">
        {#if pads.length}<Icon name="gamepad" size={13} /> {pads.join(", ")}{:else}Connect a game controller to use it as a remote.{/if}
      </p>
      <p class="note">A to play/pause · D-pad for speed and jumps · B back to start · Y show or hide · Select switches mode</p>
    </section>

    <button class="btn ghost reset" onclick={reset}>Reset to defaults</button>
  </div>
</aside>

<style>
  .inspector {
    width: 280px;
    flex: none;
    display: flex;
    flex-direction: column;
    border-left: 1px solid var(--line);
    background: var(--sidebar);
  }
  .start {
    display: flex;
    gap: 6px;
    padding: 12px;
    border-bottom: 1px solid var(--line);
  }
  .start .wide {
    flex: 1;
  }
  .recbtn {
    flex: none;
    width: 40px;
    padding: 0;
    justify-content: center;
  }
  .recbtn .dot {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--rec);
  }
  .recbtn:disabled .dot {
    opacity: 0.5;
  }
  .wide {
    width: 100%;
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
    padding: 4px 16px 16px;
  }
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
    flex: 0 1 150px;
  }
  .segmented button {
    padding: 0 8px;
    font-size: 12px;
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
  .srow:disabled {
    opacity: 0.6;
  }
  .srow .text {
    display: flex;
    flex-direction: column;
  }
  .desc {
    font-size: 11.5px;
    color: var(--ink-3);
  }
  .swatches {
    display: flex;
    gap: 6px;
    margin-bottom: 8px;
  }
  .swatch {
    width: 36px;
    height: 28px;
    border-radius: 6px;
    font-weight: 700;
    font-size: 12px;
    box-shadow: inset 0 0 0 1px var(--line-strong);
  }
  .swatch.active {
    box-shadow: 0 0 0 2px var(--ink);
  }
  .colors {
    display: flex;
    gap: 14px;
    margin-bottom: 4px;
  }
  .color {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .color input {
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: 5px;
    background: none;
    overflow: hidden;
  }
  .color input::-webkit-color-swatch-wrapper {
    padding: 0;
  }
  .color input::-webkit-color-swatch {
    border: 1px solid var(--line-strong);
    border-radius: 5px;
  }
  .btn-row {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 6px;
  }
  .note {
    margin: 8px 0 6px;
    font-size: 11.5px;
    color: var(--ink-3);
  }
  .reset {
    margin: 10px 0 0 -10px;
  }
</style>
