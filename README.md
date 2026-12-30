# ◈ Yava Dota

A Rust companion for Dota 2 on Windows and Linux/X11. Pick a threat in the draft, compare counters and collapse the menu into a translucent, click-through reminder while playing.

<img src="docs/draft.png" alt="Draft counters with simulated Axe telemetry" width="46%"> <img src="docs/meta.png" alt="Rolling pub win rates from OpenDota" width="46%">

Actual app captures. The left view uses a test GSI event. The right view shows a snapshot of public data.

## 🎮 Start

### Windows x64 from WSL

With Rust installed through rustup, run in Debian or Ubuntu WSL from the repository root

```sh
sudo apt update
sudo apt install gcc-mingw-w64-x86-64
rustup target add x86_64-pc-windows-gnu
cargo build --locked --release --target x86_64-pc-windows-gnu
explorer.exe "$(wslpath -w target/x86_64-pc-windows-gnu/release)"
```

Copy yava-dota.exe to Windows and run it there with Dota in borderless windowed mode. Use the Windows Steam installation for the GSI file. Set coach variables in Windows before launching. Ensure curl.exe is on PATH. Optional voice needs Windows builds of FFmpeg, whisper-cli and espeak-ng. Run `ffmpeg -list_devices true -f dshow -i dummy` in PowerShell and set `$env:YAVA_MIC` to the exact audio device name without the audio= prefix. Use a Windows path for YAVA_WHISPER.

### Linux

Use a composited X11 desktop with OpenGL and Dota in borderless windowed mode. Exclusive fullscreen and native Wayland are unsupported. Install current stable Rust with Cargo. On Debian or Ubuntu run

```sh
sudo apt install build-essential pkg-config libx11-6 libxcursor1 libxi6 libxrandr2 libxkbcommon-x11-0 libgl1 libegl1 curl
cargo run --release
```

### Controls

Drag **YAVA** to reposition. These shortcuts are grabbed globally while running, so clear conflicting game or desktop bindings first.

| Key | Action |
| --- | --- |
| F8 | Switch between interactive menu and click-through HUD |
| F9 | Hide overlay or reopen menu |
| F10 | Quit |

## 📡 Connect Dota

1. In Steam, browse Dota's installed files. Copy [gamestate_integration_yava.cfg](gamestate_integration_yava.cfg) into `game/dota/cfg/gamestate_integration/` under that folder. Create the directory if needed.
2. Add `-gamestateintegration` to Steam launch options and restart Dota.
3. Try a bot match. Look for your hero and clock in the header and inventory under Items. After 15 seconds without updates the display returns to waiting.

Test without Dota while Yava runs

```sh
curl -i -H 'Content-Type: application/json' -d '{"map":{"clock_time":419},"hero":{"name":"npc_dota_hero_axe"},"items":{"slot0":{"name":"item_blink"}}}' http://127.0.0.1:38765/
```

The HTTP listener accepts unauthenticated local snapshots. Other processes on this machine can submit test data. See the [community GSI reference](https://github.com/xzion/dota2-gsi).

## 🧭 Make a decision

- **Draft** — Choose one of eight threats manually. For example, select Illusions to compare Earthshaker and Axe. Suggestions are hand-written and can age with patches.
- **Items** — Check the suggested response and how to use it. The HUD pins the selected threat and item. Rules do not evaluate your entire build.
- **Meta** — Opening this tab fetches [OpenDota heroStats](https://api.opendota.com/api/heroStats) and [Valve's patch list](https://www.dota2.com/datafeed/patchnoteslist). Filter by hero or role. Heroes with at least 10,000 pub picks are sorted by wins divided by picks. Bars span 40–60%. The sample can include earlier patches.
- **Coach** — Include your role, budget and visible opponents in your question for more specific tradeoffs.

## 🤖 Configure an OpenAI-compatible coach

Set these in the shell that launches Yava. Use your server's model ID and API base including any version prefix.

```sh
export YAVA_BASE=http://127.0.0.1:8080/v1
export YAVA_MODEL=your-model-id
# For authenticated servers, set YAVA_KEY through your secret manager.
cargo run --release
```

Use HTTPS for remote providers. **Send** posts one question, the selected threat and available hero, clock and inventory to the configured Chat Completions endpoint. No chat history is retained between requests. Verify model advice against in-game tooltips.

## 🎙️ Local voice

Install FFmpeg with PulseAudio input, eSpeak NG and [whisper.cpp](https://github.com/ggml-org/whisper.cpp). Put the built whisper-cli on PATH and download the tiny English model using the project's model script.

```sh
sudo apt install ffmpeg espeak-ng
export YAVA_WHISPER=/absolute/path/to/ggml-tiny.en.bin
cargo run --release
```

Choose **Record 5s**, review the transcript, then **Send**. Enable **Speak answer** for local playback. Audio stays local. A remote coach receives the reviewed text.

## ⚠️ Fair play

Independent project with no Valve endorsement or guarantee of account safety. Read [Valve's anti-cheat statement](https://www.dota2.com/newsentry/3677788723152833273) and check competition rules before use. Yava uses GSI HTTP messages, manual choices and public stats. It does not inspect game memory, inject code, automate inputs or profile opponents. Keep it to practice or offline review if unsure.

## 🧪 Development

Run `cargo test` and `cargo clippy --all-targets -- -D warnings`. To regenerate the app captures from the repository root, launch with `YAVA_SCREENSHOT=draft` or `YAVA_SCREENSHOT=meta`. Meta capture requires network access.
