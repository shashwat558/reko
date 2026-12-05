# Reko

A free, open-source teleprompter for Linux, macOS and Windows. It floats above your other windows, sits right under your webcam, and runs fully offline.

## Features (v0.1)

- **Floating prompter.** Stays on top of every window. Drag it anywhere, resize it, or snap it under the camera with one click.
- **Lock mode.** Clicks pass through the prompter to the app behind it.
- **Smooth scrolling.** Constant speed with eased starts and stops, a countdown, and fine speed control.
- **Reading line.** A marker plus dimming of text you've already read.
- **Script markup.** `# sections`, `**emphasis**`, `[notes to self]`, `[pause]` stops, `---` dividers.
- **Jump around.** Scroll by hand, click any word to read from there, jump back or forward a few lines.
- **Mirror mode.** Flip horizontally or vertically for beam-splitter glass rigs.
- **Full-screen mode** on any display.
- **Global shortcuts** that work while another app is focused, plus Bluetooth presentation clickers (Page Up / Page Down).
- **Script library.** Search, autosave, and import/export of `.txt` and `.md`.
- **Your data stays on your machine.** No account, no telemetry. Data lives in `~/.local/share/reko/` on Linux.

## Roadmap

1. ~~Core prompter~~
2. Voice follow: scrolls as you speak, with offline speech recognition (sherpa-onnx), a sound-activated mode and voice commands
3. Hidden from screen sharing (macOS, Windows), notch placement, phone remote over Wi-Fi
4. `.docx` / `.pdf` import, rehearsal stats (pace, skipped lines), optional AI rewrite with your own API key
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

Change them in the app under the keyboard icon. In the prompter window itself: Space, ↑ ↓, ← →, Home, + −, M (mirror), F (full screen), L (lock).

On **GNOME Wayland**, apps can't listen for keys in the background, so Reko adds these as GNOME custom shortcuts. Turn that on from the Shortcuts dialog. Each shortcut runs `reko --action <name>`, which you can also use from scripts.

## Linux notes

- Reko runs through XWayland on Wayland sessions so the prompter can stay on top. Set `REKO_NATIVE_WAYLAND=1` to opt out.
- Linux has no way to hide one window from screen sharing. Put the prompter on a screen you don't share, or hide it with Ctrl+Alt+H.

## Build

Requires Rust, Node 20+, and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
npm install
npm run tauri dev      # run
npm run tauri build    # installers: .deb/.rpm/AppImage, .dmg, .msi
```

MIT licensed.
