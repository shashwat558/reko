// Rehearsal takes: what happened while you read a script through.
//
// A take starts when you press play and ends when you go back to the start,
// load another script, or change mode. It's saved whenever playback stops
// (and every 20 s while running), so closing the prompter loses nothing.

export type Mode = "constant" | "voice" | "sound";

export interface Skipped {
  from: number;
  to: number;
  text: string;
}

export interface TakeSummary {
  id?: string;
  started?: number;
  mode: Mode;
  /** Time spent playing (pauses excluded), ms. */
  activeMs: number;
  /** Time from first play to last activity, ms. */
  wallMs: number;
  /** Voice and sound modes: time you were actually talking, ms. */
  speakingMs: number;
  totalWords: number;
  wordsRead: number;
  /** Words per minute over the playing time. */
  wpm: number;
  /** Words per minute for each PACE_STEP seconds of playing time. */
  pace: number[];
  paceStep: number;
  skipped: Skipped[];
  backJumps: number;
  finished: boolean;
  targetWpm: number;
  /** Video file recorded during this take, if any. */
  recording?: string;
}

export const PACE_STEP = 15;
const MIN_ACTIVE_MS = 15_000;
const MIN_WORDS = 15;
const MIN_SKIP = 5;

export class Take {
  readonly id = crypto.randomUUID();
  readonly started = Date.now();
  private reached: Uint8Array;
  private last = -1; // last word position
  private activeMs = 0;
  private speakingMs = 0;
  private lastActivity = Date.now();
  private windowMs = 0;
  private windowWords = 0;
  private pace: number[] = [];
  private backJumps = 0;
  /** Set when this take was recorded on camera. */
  recording: string | undefined;

  constructor(
    readonly mode: Mode,
    private words: string[],
    private targetWpm: number,
    startWord: number,
  ) {
    this.reached = new Uint8Array(words.length);
    this.last = startWord - 1;
  }

  /** Advance the clock. Call regularly while the prompter is open. */
  tick(dtMs: number, active: boolean, speaking: boolean) {
    if (!active) return;
    this.activeMs += dtMs;
    if (speaking) this.speakingMs += dtMs;
    this.lastActivity = Date.now();
    this.windowMs += dtMs;
    if (this.windowMs >= PACE_STEP * 1000) {
      this.pace.push(Math.round((this.windowWords / this.windowMs) * 60_000));
      this.windowMs = 0;
      this.windowWords = 0;
    }
  }

  /** Reading moved forward on its own (scrolling or following your voice) to `word`. */
  read(word: number, maxStep = Infinity) {
    word = Math.min(word, this.words.length - 1);
    if (word <= this.last) return;
    if (word - this.last > maxStep) {
      // Voice follow jumped ahead: the words in between weren't spoken.
      this.moved(word);
      return;
    }
    for (let i = Math.max(0, this.last + 1); i <= word; i++) {
      if (!this.reached[i]) {
        this.reached[i] = 1;
        this.windowWords++;
      }
    }
    this.last = word;
  }

  /** You jumped somewhere (click, keys, scroll wheel, voice command). */
  moved(word: number) {
    word = Math.max(0, Math.min(word, this.words.length - 1));
    if (word < this.last - 3) this.backJumps++;
    this.last = word - 1;
  }

  summary(): TakeSummary | null {
    const wordsRead = this.reached.reduce((n, r) => n + r, 0);
    // Recorded takes are always kept, however short: the video exists either way.
    if (!this.recording && (this.activeMs < MIN_ACTIVE_MS || wordsRead < MIN_WORDS)) return null;
    // Skipped: unread runs between the first and last words you read.
    const first = this.reached.indexOf(1);
    const lastRead = this.reached.lastIndexOf(1);
    const skipped: Skipped[] = [];
    let i = first;
    while (i >= 0 && i <= lastRead) {
      if (this.reached[i]) {
        i++;
        continue;
      }
      const from = i;
      while (i <= lastRead && !this.reached[i]) i++;
      const to = i - 1;
      if (to - from + 1 >= MIN_SKIP) skipped.push({ from, to, text: excerpt(this.words, from, to) });
    }
    const pace = [...this.pace];
    // Include the last partial window if it's long enough to mean something.
    if (this.windowMs >= 5000) pace.push(Math.round((this.windowWords / this.windowMs) * 60_000));
    return {
      mode: this.mode,
      activeMs: Math.round(this.activeMs),
      wallMs: this.lastActivity - this.started,
      speakingMs: Math.round(this.speakingMs),
      totalWords: this.words.length,
      wordsRead,
      wpm: this.activeMs > 0 ? Math.round((wordsRead / this.activeMs) * 60_000) : 0,
      pace,
      paceStep: PACE_STEP,
      skipped,
      backJumps: this.backJumps,
      finished: lastRead >= this.words.length - 3,
      targetWpm: this.targetWpm,
      ...(this.recording ? { recording: this.recording } : {}),
    };
  }
}

function excerpt(words: string[], from: number, to: number): string {
  const n = to - from + 1;
  if (n <= 14) return words.slice(from, to + 1).join(" ");
  return `${words.slice(from, from + 7).join(" ")} … ${words.slice(to - 4, to + 1).join(" ")}`;
}
