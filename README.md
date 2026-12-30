# ◈ Yava Dota

A Rust companion for Dota 2 on Windows and Linux/X11. Pick a threat in the draft, compare counters and collapse the menu into a translucent, click-through reminder while playing.

<img src="docs/draft.png" alt="Draft counters with simulated Axe telemetry" width="46%"> <img src="docs/meta.png" alt="Rolling pub win rates from OpenDota" width="46%">

<img src="docs/items.png" alt="Axe item rankings and team suggestions" width="46%"> <img src="docs/live.png" alt="Live timing reminders and farm route" width="46%">

App captures use simulated GSI events and real OpenDota responses.

**Upgrading?** Replace the old GSI file with the new version and restart Dota. It adds player, abilities and minimap sections. Without them the coach has limited context.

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
- **Items** — Follow your GSI hero or type a name and pick from the list. Opening Items requests [purchase counts by phase](https://api.opendota.com/api/heroes/2/itemPopularity) from OpenDota for the selected hero. These are independent rankings, so avoid treating them as a purchase sequence. Choose Core or Support, then add comma-separated full hero names to supplement recognized markers. Try Sniper as an ally and Riki as an enemy. Local rules cover a subset of matchups. The HUD pins a manually selected threat and item.
- **Meta** — Opening this tab fetches [OpenDota heroStats](https://api.opendota.com/api/heroStats) and [Valve's patch list](https://www.dota2.com/datafeed/patchnoteslist). Filter by hero or role. Heroes with at least 10,000 pub picks are sorted by wins divided by picks. Bars span 40–60%. The sample can include earlier patches.
- **Coach** — Use Next item, Rotation or Teamfight, review the context and send. Enable Auto-coach for periodic suggestions. F8 shows the latest answer for 30 seconds in the compact HUD.
- **Live** — See the next rune times, stack cues and farm priorities by role, clock and observed risk. Pull timing is approximate. Tune the second for your camp in Settings. Routes are general advice without pathfinding or camp occupancy data.

### ⏱️ How reminders work

The HUD follows the GSI game clock. Default assumptions are river runes every two minutes (water before 6:00), bounty runes every three and stacking near :53 from minute one. These are standard-mode estimates. Turn off individual reminders for other modes.

Mark **Roshan killed now** on Live and adjust the kill number if needed. The estimate starts at 8–11 minutes after the first marked kill and shifts earlier by one minute per subsequent kill down to 5–8 minutes. Check the pit yourself. These assumptions can change with [patches](https://www.dota2.com/patches/7.42). The [GSI map reference](https://github.com/antonpup/Dota2GSI/blob/master/Dota2GSI/Nodes/Map.cs) labels the direct Roshan timer spectator-only.

Map risk requires identifiable hero markers, teams and positions from GSI. Two distinct enemies within 2,200 units trigger a proximity warning. Losing two markers together on a populated map prompts a lane check for ten game seconds. Illusions, missing fields and gaps in telemetry can cause false or absent alerts. No screen capture, fog inference or prediction of enemy intent is involved.

## 🤖 Configure an OpenAI-compatible coach

<img src="docs/settings.png" alt="Model, microphone, speech and HUD preferences" width="48%">

Open **Settings** and choose a preset or enter a custom base URL, then enter the model ID and optional key. Changing the endpoint clears the key. Settings apply immediately. **Save settings** stores preferences in `%APPDATA%/yava-dota/settings.json` or `~/.config/yava-dota/settings.json` on Linux. Keys and Auto-coach are session-only. Avoid secrets in the base URL.

Alternatively set these in the shell that launches Yava. Use your server's model ID and API base including any version prefix.

```sh
export YAVA_BASE=http://127.0.0.1:8080/v1
export YAVA_MODEL=your-model-id
# For authenticated servers, set YAVA_KEY through your secret manager.
cargo run --release
```

Use HTTPS for remote providers. **Send** posts the question and previewed context to Chat Completions. This includes available clock, score, hero condition, economy, KDA, abilities, inventory, observed and entered lineups, selected role, loaded builds and estimated Roshan window. Steam IDs and raw GSI payloads are excluded. Prior chat is not included.

**Auto-coach** sends a separate short prompt with this context during active play, starting immediately and then every 120 game seconds. Provider fees may apply. Hiding the overlay pauses new automatic requests. In-flight requests can still complete. A detected match reset or provider error disables automatic requests. Verify model advice against in-game tooltips.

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

The entry point handles the overlay and message loop. UI tabs live in `panels.rs`, preferences in `settings.rs`, GSI parsing in `gsi.rs`, match logic in `live.rs`, and recommendations in `builds.rs` and `draft.rs`. Provider requests, microphone input and OS shortcuts live in `io.rs`, `speech.rs` and `hotkeys.rs`. Bundled display names and IDs come from [OpenDota heroStats](https://api.opendota.com/api/heroStats) and [item constants](https://api.opendota.com/api/constants/items).

Run `cargo test` and `cargo clippy --all-targets -- -D warnings`. To regenerate the app captures from the repository root, launch with `YAVA_SCREENSHOT=draft` or `YAVA_SCREENSHOT=meta`. Meta capture requires network access.
