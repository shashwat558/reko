// Prompter look and behaviour. Shared by the library window and the prompter:
// any change is saved and broadcast so both stay in step.

import { emit, listen } from "@tauri-apps/api/event";
import { api } from "./api";

export interface PrompterSettings {
  font: "inter" | "system" | "serif" | "mono" | "readable";
  fontSize: number; // px
  weight: number;
  lineHeight: number;
  margin: number; // % of width on each side
  align: "left" | "center";
  textColor: string;
  bgColor: string;
  bgOpacity: number; // 0..1
  mirrorX: boolean;
  mirrorY: boolean;
  readingLine: boolean;
  readingLinePos: number; // 0..1 from the top
  dimRead: boolean;
  speed: number; // tenths of a line per second
  countdown: number; // seconds, 0 = off
  stopAtPause: boolean;
  jumpLines: number;
  wpm: number;
  showProgress: boolean;
  /** constant: fixed speed · voice: follows your words · sound: moves while you talk */
  mode: "constant" | "voice" | "sound";
  voiceModel: string;
  micDevice: string; // "" = system default
  voiceCommands: boolean;
  highlightWord: boolean;
  showHeard: boolean;
  dockTop: boolean;
  aiModel: string;
  /** Recorder: device ids ("" = default), height of the video, preview options. */
  recCamera: string;
  recMic: string;
  recQuality: "720" | "1080";
  recMirror: boolean;
  recGrid: boolean;
  recStartPrompter: boolean;
  recNoise: boolean;
  recClean: boolean;
}

export const DEFAULTS: PrompterSettings = {
  font: "inter",
  fontSize: 40,
  weight: 600,
  lineHeight: 1.4,
  margin: 6,
  align: "left",
  textColor: "#f5f5f5",
  bgColor: "#0b0b0b",
  bgOpacity: 0.82,
  mirrorX: false,
  mirrorY: false,
  readingLine: true,
  readingLinePos: 0.3,
  dimRead: true,
  speed: 4,
  countdown: 3,
  stopAtPause: true,
  jumpLines: 3,
  wpm: 140,
  showProgress: true,
  mode: "constant",
  voiceModel: "en-zipformer",
  micDevice: "",
  voiceCommands: true,
  highlightWord: true,
  showHeard: false,
  dockTop: false,
  aiModel: "claude-opus-5-5",
  recCamera: "",
  recMic: "",
  recQuality: "1080",
  recMirror: true,
  recGrid: false,
  recStartPrompter: true,
  recNoise: false,
  recClean: true,
};

export const FONTS: Record<PrompterSettings["font"], { label: string; stack: string }> = {
  inter: { label: "Inter", stack: '"Inter Variable", system-ui, sans-serif' },
  system: { label: "System", stack: 'system-ui, "Ubuntu Sans", "Segoe UI", "SF Pro Text", sans-serif' },
  readable: { label: "Wide", stack: 'Verdana, "DejaVu Sans", Tahoma, sans-serif' },
  serif: { label: "Serif", stack: 'Georgia, "DejaVu Serif", "Noto Serif", serif' },
  mono: { label: "Mono", stack: '"JetBrains Mono", "Ubuntu Mono", "DejaVu Sans Mono", Menlo, Consolas, monospace' },
};

export const settings: PrompterSettings = $state({ ...DEFAULTS });

const KEY = "prompter";
const EVENT = "reko:settings";
let saveTimer: ReturnType<typeof setTimeout> | undefined;
let applyingRemote = false;

function sanitize(raw: unknown): PrompterSettings {
  const out = { ...DEFAULTS };
  if (raw && typeof raw === "object") {
    for (const k of Object.keys(DEFAULTS) as (keyof PrompterSettings)[]) {
      const v = (raw as Record<string, unknown>)[k];
      if (v !== undefined && typeof v === typeof DEFAULTS[k]) (out as Record<string, unknown>)[k] = v;
    }
  }
  return out;
}

export async function loadSettings() {
  try {
    const json = await api.getSetting(KEY);
    if (json) Object.assign(settings, sanitize(JSON.parse(json)));
  } catch (e) {
    console.warn("settings", e);
  }
  await listen<PrompterSettings>(EVENT, (ev) => {
    applyingRemote = true;
    Object.assign(settings, sanitize(ev.payload));
    applyingRemote = false;
  });
}

/** Change some settings: applies locally, tells other windows, saves shortly after. */
export function update(patch: Partial<PrompterSettings>) {
  Object.assign(settings, patch);
  if (applyingRemote) return;
  const snapshot = $state.snapshot(settings);
  emit(EVENT, snapshot);
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => api.setSetting(KEY, JSON.stringify(snapshot)), 300);
}

export function reset() {
  update({ ...DEFAULTS });
}

export function clamp(v: number, lo: number, hi: number) {
  return Math.min(hi, Math.max(lo, v));
}
