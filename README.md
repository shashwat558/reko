# Reko

A free, open-source teleprompter for Linux, macOS and Windows. It floats above your other windows, sits right under your webcam, and runs fully offline.

## Features

- **Voice follow.** Scrolls as you speak, word by word, and pauses when you pause. Handles ad-libs, misheard words, skipped sentences and jumping back. Speech recognition runs on your computer: no internet, no account.
- **Sound mode.** Scrolls only while you're talking. Works in any language.
- **Voice commands.** Say "go back", "go next" or "go to the top".
- **Floating prompter.** Stays on top of every window. Drag it anywhere, resize it, or snap it under the camera with one click.
- **Lock mode.** Clicks pass through the prompter to the app behind it.
- **Smooth scrolling.** Constant speed with eased starts and stops, a countdown, and fine speed control.
- **Reading line.** A marker plus dimming of text you've already read.
- **Script markup.** `# sections`, `**emphasis**`, `[notes to self]`, `[pause]` stops, `---` dividers.
- **Jump around.** Scroll by hand, click any word to read from there, jump back or forward a few lines.
- **Mirror mode.** Flip horizontally or vertically for beam-splitter glass rigs.
- **Full-screen mode** on any display. Each display remembers where you put the prompter.
- **Dock to the top edge.** Sits flush under the camera. On MacBooks it sits over the menu bar and wraps around the notch.
- **Hidden from screen sharing** on Windows (Zoom, Teams, Meet, OBS and recordings don't see it). On macOS most apps can't see it, but some apps on macOS 15 and later still can, so share a single window to be safe. Linux has no way to hide a window from capture.
- **Floats over full-screen apps** on macOS, on every Space.
- **Phone remote.** Scan a QR code and your phone becomes a remote, showing the script in step with the prompter. No app to install. It works on your local network only, and the link carries a private code.
- **Game controllers** as remotes: Xbox, PlayStation, Switch Pro, 8BitDo.
- **Global shortcuts** that work while another app is focused, plus Bluetooth presentation clickers (Page Up / Page Down).
- **Script library.** Search and autosave. Import Word (`.docx`), OpenDocument (`.odt`), PDF, `.txt` and `.md`, by button or by dropping files on the window. Headings and bold carry over from Word.
- **Rehearsal stats.** Every take is recorded: time, pace against your target, how much you covered, which passages you skipped, and how often you went back. Voice mode charts your real speaking pace over the take.
- **Rewrite with Claude** (optional, uses your own Anthropic API key): make it sound spoken, tighten, fit to a time, simplify, fix typos, add sections and pauses, write a script from notes, or give your own instruction. Works on the whole script or just the selection, streams in, and Undo puts it back. The key is kept in your system keychain, and text goes to Anthropic only when you run a rewrite.
- **Your data stays on your machine.** No account, no telemetry. Data lives in `~/.local/share/reko/` on Linux.

## Roadmap

1. ~~Core prompter~~
2. ~~Voice follow, sound mode, voice commands~~
3. ~~Hidden from screen sharing, top-edge and notch docking, phone remote, game controllers~~
4. ~~`.docx` / `.pdf` import, rehearsal stats, AI rewrite with your own API key~~
5. Camera recording with the script on screen, signed installers, auto-update

## Shortcuts

| Anywhere | |
|---|---|
| Ctrl+Alt+Space | Play / pause |
| Ctrl+Alt+= / Ctrl+Alt+− | Faster / slower |
| Ctrl+Alt+PgUp / PgDn | Jump back / forward |
| Ctrl+Alt+Home | Back to start |
| Ctrl+Alt+H | Show / hide prompter |
| Ctrl+Alt+L | Lock / unlock prompter |
| Ctrl+Alt+M | Switch scroll mode (constant / voice / sound) |

Game controller: A plays or pauses, the d-pad changes speed (up and down) or jumps (left and right), LB and RB jump, B goes back to the start, Y shows or hides the prompter, and Select switches mode.

Change them in the app under the keyboard icon. In the prompter window itself: Space, ↑ ↓, ← →, Home, + −, M (mirror), F (full screen), L (lock).

On **GNOME Wayland**, apps can't listen for keys in the background, so Reko adds these as GNOME custom shortcuts. Turn that on from the Shortcuts dialog. Each shortcut runs `reko --action <name>`, which you can also use from scripts.

## Voice languages

Pick a language in the app under Scroll mode → Voice. Reko downloads it once and then works offline. Models run through [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx).

| Language | Model | Size | License |
|---|---|---|---|
| English | Zipformer 20M | 121 MB | Apache-2.0 |
| English, most accurate (needs a fast CPU) | NVIDIA NeMo FastConformer 80 ms | 98 MB | CC-BY-4.0 |
| Spanish, French, German | Kroko ASR by Banafo | 54–118 MB | CC-BY-SA |
| Russian, Bengali | Vosk by Alpha Cephei | 22–83 MB | Apache-2.0 |
| Chinese, Korean | Zipformer | 70–398 MB | Apache-2.0 |
| Arabic, Indonesian, Japanese, Russian, Thai, Vietnamese, Chinese + English | Zipformer | 247 MB | Apache-2.0 |

Sound mode uses Silero VAD (MIT). Models are stored in `~/.local/share/reko/models/`.

Command-line checks: `reko --install-model <id>`, `reko --voice-test <id> <file.wav> "script text"`, `reko --mic-test [seconds]` (live mic level and talking/quiet decisions), `reko --gate-test <16kHz.wav>`, `reko --import-test <file>` (shows what importing a document produces), `ANTHROPIC_API_KEY=… reko --ai <task> <file> [model]` (runs a rewrite in the terminal).

## Linux notes

- Reko runs through XWayland on Wayland sessions so the prompter can stay on top. Set `REKO_NATIVE_WAYLAND=1` to opt out.
- GNOME keeps windows below its top bar, so a docked prompter sits just under it.
- Controllers need read access to `/dev/input` (the default on most desktops).
- Linux has no way to hide one window from screen sharing. Put the prompter on a screen you don't share, or hide it with Ctrl+Alt+H.

## Build

Requires Rust, Node 20+, and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
npm install
npm run tauri dev      # run
npm run tauri build    # installers: .deb/.rpm/AppImage, .dmg, .msi
```

MIT licensed.
