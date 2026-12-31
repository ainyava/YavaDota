# ◈ Yava Dota

A Rust companion for Dota 2 on Windows and Linux/X11. Pick a threat in the draft, compare counters and collapse the menu into a translucent, click-through reminder while playing.

<img src="docs/draft.png" alt="Draft counters with simulated Axe telemetry" width="46%"> <img src="docs/meta.png" alt="Rolling pub win rates from OpenDota" width="46%">

<img src="docs/items.png" alt="Axe item rankings and team suggestions" width="46%"> <img src="docs/live.png" alt="Live timing reminders and farm route" width="46%">

<img src="docs/review.png" alt="Sample death review" width="46%">

App captures use simulated GSI events and real OpenDota responses.

**Upgrading?** Replace the old GSI file with the new version and restart Dota. It requests events, buildings, couriers, objectives and other sections described by the [community GSI schema](https://github.com/antonpup/Dota2GSI/blob/master/Dota2GSI/GameState.cs). Dota controls which fields are available. Some sections are only requested for future use.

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

Copy yava-dota.exe to Windows and run it there with Dota in borderless windowed mode. Use the Windows Steam installation for the GSI file. Set coach variables in Windows before launching. Optional voice needs Windows builds of FFmpeg, whisper-cli and espeak-ng. Run `ffmpeg -list_devices true -f dshow -i dummy` in PowerShell and set `$env:YAVA_MIC` to the exact audio device name without the audio= prefix. Use a Windows path for YAVA_WHISPER.

Yava uses an always-on-top desktop window. True exclusive fullscreen bypasses that window. On Windows, Dota’s fullscreen setting may still work when [Fullscreen Optimizations](https://devblogs.microsoft.com/directx/demystifying-full-screen-optimizations/) keeps desktop composition available. If Yava disappears when Dota has focus, use borderless windowed mode.

### Linux

Use a composited X11 desktop with OpenGL and Dota in borderless windowed mode. Exclusive fullscreen and native Wayland are unsupported. Install current stable Rust with Cargo. On Debian or Ubuntu run

```sh
sudo apt install build-essential pkg-config libx11-6 libxcursor1 libxi6 libxrandr2 libxkbcommon-x11-0 libgl1 libegl1 curl
cargo run --release
```

### Controls

Drag the menu header to move the overlay. For precise placement, click **Move HUD**, drag the compact header, then press **F8** to lock the HUD and pass clicks through to Dota. The menu and HUD share a position for the session.

Under **Settings**, adjust background opacity separately for the menu (82% by default) and HUD (55%). Text boxes, buttons and other controls follow the background opacity. Text stays opaque. Click **Save settings** at the bottom to keep the values across launches.

Yava observes these keys globally without reserving them. The focused app also receives them, so shared bindings can trigger both actions. Under **Settings → Hotkeys**, choose F1–F12, A–Z or 0–9 with optional Ctrl, Shift or Alt. Press the modifier first. Changes take effect immediately, including while typing in other apps. Choosing an existing binding swaps the actions. Use **Reset hotkeys** for the defaults below and **Save settings** to persist your choices. Opening the menu by hotkey leaves focus with the current app until you click the menu.

| Key | Action |
| --- | --- |
| F7 | Hold to talk after enabling it in Settings |
| F8 | Switch menu / HUD or lock the HUD after moving |
| F9 | Hide menu and HUD or reopen menu |
| F10 | Quit |

Active notifications appear as separate click-through text near the top center of the screen, including while F9 hides the menu and HUD. Event cues expire after eight game seconds. Timing reminders follow their own countdowns. During fights, only the highest-priority active alert is shown. Adjust event notifications and reminders in Settings.

## 📡 Connect Dota

1. In Steam, browse Dota's installed files. Copy [gamestate_integration_yava.cfg](gamestate_integration_yava.cfg) into `game/dota/cfg/gamestate_integration/` under that folder. Create the directory if needed.
2. Add `-gamestateintegration` to Steam launch options and restart Dota.
3. Try a bot match. Look for your hero and clock in the header and inventory under Items. After 15 seconds without updates the display returns to waiting.

Test without Dota while Yava runs

```sh
curl -i -H 'Content-Type: application/json' -d '{"map":{"clock_time":419},"hero":{"name":"npc_dota_hero_axe"},"items":{"slot0":{"name":"item_blink"}}}' http://127.0.0.1:38765/
```

The HTTP listener accepts unauthenticated local snapshots. Other processes on this machine can submit test data. See the [community GSI reference](https://github.com/xzion/dota2-gsi).

## 🧭 Choose a mode

Start in **Player**. Changing mode in Settings clears the active session and disables automatic coaching.

| Mode | Data and coaching |
| --- | --- |
| Player | Local GSI, observed markers and manual picks. Stores personal stats and lineups locally. |
| Practice | Local feed with a 60-second last-hit drill in Review. Practice results stay separate from progression. |
| Spectator / Replay | Open Live while observing a Dota feed with nested team2/team3 hero or player objects. Shows observed team net worth, KDA, hero and item icons. The strip uses Radiant and Dire. |

A mode switch cannot unlock missing fields. Player and Practice reject nested observer feeds. Spectator mode ignores normal player snapshots. Select it before opening a replay in Dota. Yava does not parse .dem files.

## 🧭 Make a decision

- **Draft** — Choose one of eight threats manually. For example, select Illusions to compare Earthshaker and Axe. Suggestions are hand-written and can age with patches.
- **Items** — Follow your GSI hero or type a name and pick from the list. Detecting your hero or selecting a build requests [purchase counts by phase](https://api.opendota.com/api/heroes/2/itemPopularity) from OpenDota for the selected hero. These are independent rankings, so avoid treating them as a purchase sequence. Choose Core or Support, then add comma-separated full hero names to supplement recognized markers. Try Sniper as an ally and Riki as an enemy. Local rules cover a subset of matchups. The HUD pins a manually selected threat and item.
- **Meta** — Opening this tab fetches [OpenDota heroStats](https://api.opendota.com/api/heroStats) and [Valve's patch list](https://www.dota2.com/datafeed/patchnoteslist). Filter by hero or role. Heroes with at least 10,000 pub picks are sorted by wins divided by picks. Bars span 40–60%. The sample can include earlier patches.
- **Coach** — Use Next item, Rotation or Teamfight, review the context and send. Enable Auto-coach for periodic suggestions. F8 shows the latest answer for 30 seconds in the compact HUD.
- **Live** — See the next rune times, stack cues and farm priorities by role, clock and observed risk. Pull timing is approximate. Tune the second for your camp in Settings. Routes are general advice without pathfinding or camp occupancy data.

- **Review** — Compare last hits, GPM, XPM and deaths with prior samples for this hero, role and game minute. A first match establishes the baseline. Inspect your recent death, inventory changes and event log. Death analysis samples the preceding 30 seconds, including health, mana, observed disables and ready items. Short effects may be missed. Damage attribution and exact spell causes are unavailable.

**Draft memory** keeps the two lineups visible on every menu. When GSI supplies team picks and your side, Yava records the opposing picks even before their first minimap appearance. Coach receives the current enemy roster separately from visible markers and previous drafts. Marker disappearance removes a hero from the visible list while preserving the observed roster for later AI questions. Manual names supplement it. When a nonzero match ID is available, Player mode restores saved picks on reconnect. A different ID or significant clock rewind resets the session. Hero and item icons load from Valve's Steam CDN and cache beside settings. Hover for names. The first request needs internet access and discloses the requested asset to the CDN.

**Build paths** show Standard, Survive and Pressure choices. Hover an icon for its name. Gold gaps credit owned components and subtract current gold. Estimated times assume unchanged GPM and no intervening expenses. Recommendations combine popularity, role defaults and matchup rules. Verify recipe prices and special hero rules after patches. Talent ordering uses role and risk keywords, and ability suggestions use common level gates. Confirm that the proposed skill is trainable.

**Personal progression** uses local SQLite (progress.sqlite beside settings). Once per minute, Yava stores performance samples. Each game's best sampled score earns one XP per last hit and ten per kill or assist. Every 500 XP gives one local level. Core and support use different 10-minute challenges. This progression is independent of Valve rewards.

### ⏱️ How reminders work

The HUD follows the GSI game clock. Default assumptions are river runes every two minutes (water before 6:00), bounty runes every three and stacking near :53 from minute one. These are standard-mode estimates. Turn off individual reminders for other modes.

Yava recognizes Roshan kills and Aegis pickups when the events array supplies them. If a kill is missing, mark **Roshan killed now** on Live and adjust the kill number if needed. The estimate starts at 8–11 minutes after the first marked kill and shifts earlier by one minute per subsequent kill down to 5–8 minutes. Check the pit yourself. These assumptions can change with [patches](https://www.dota2.com/patches/7.42). The [GSI map reference](https://github.com/antonpup/Dota2GSI/blob/master/Dota2GSI/Nodes/Map.cs) labels the direct Roshan timer spectator-only.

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

Use HTTPS for remote providers. **Send** posts the question and previewed context to Chat Completions. This includes available clock, score, hero condition, economy, KDA, abilities, inventory, observed and entered lineups, selected role, loaded builds and estimated Roshan window. Coach context also includes the five most recently saved nonempty drafts from other matches, newest first. Each side combines observed and manually entered picks. These historical lineups are included in manual, voice and automatic requests to your configured provider. Historical match IDs, Steam IDs and raw GSI payloads are excluded. Prior chat is not included.

**Auto-coach** sends a separate short prompt with this context during active play, starting immediately and then every 120 game seconds. Level changes, major inventory changes, deaths, farming pace and Roshan preparation can trigger earlier prompts, with a 30-game-second minimum between automatic requests. The context includes recent events, death review, purchase observations, skill and farming advice and personal benchmarks. Provider fees may apply. Hiding the overlay pauses new automatic requests. In-flight requests can still complete. A detected match reset or provider error disables automatic requests. Verify model advice against in-game tooltips.

## 🎙️ Local voice

Install FFmpeg with PulseAudio input, eSpeak NG and [whisper.cpp](https://github.com/ggml-org/whisper.cpp). Put the built whisper-cli on PATH and download the tiny English model using the project's model script.

```sh
sudo apt install ffmpeg espeak-ng
export YAVA_WHISPER=/absolute/path/to/ggml-tiny.en.bin
cargo run --release
```

Enable **F7 hold-to-talk** under Settings. Hold F7 anywhere while Yava is visible, then release to transcribe (20-second cap). The default puts the transcript in Coach for review. Opt into sending it automatically with match context if desired. F7 is observed globally and may also activate an existing game binding.

Alternatively choose **Record 5s**, review the transcript, then **Send**. Enable **Speak answer** for local playback. Audio stays local. A remote coach receives submitted text and context.

## ⚠️ Fair play

Independent project with no Valve endorsement or guarantee of account safety. Read [Valve's anti-cheat statement](https://www.dota2.com/newsentry/3677788723152833273) and check competition rules before use. Yava uses GSI HTTP messages, manual choices and public stats. It does not inspect game memory, inject code, automate inputs or profile opponents. Keep it to practice or offline review if unsure.

## 🧪 Development

### Reproduce a session

Set `YAVA_RECORD` to a new JSONL file path before launching to capture player snapshots. It refuses to overwrite an existing file. Store recordings privately. They include match identifiers, items, event and minimap data. Replay with `YAVA_REPLAY` in a separate launch. Playback starts in Practice with the HTTP listener disabled and skips long gaps. These files are local test fixtures.

```sh
YAVA_RECORD=practice.jsonl cargo run
YAVA_REPLAY=practice.jsonl cargo run
```

The entry point starts the workers. `app.rs` processes messages. The `engine` modules handle live observations, draft, purchases, skills, farming and death analysis. `gsi` handles ingestion and replay. Other modules separate UI, voice, platform hotkeys, notifications, storage, providers and AI. HTTP requests use reqwest and SQLite is bundled.

Bundled metadata comes from OpenDota [heroStats](https://api.opendota.com/api/heroStats), [items](https://api.opendota.com/api/constants/items), [hero abilities](https://api.opendota.com/api/constants/hero_abilities) and [talents](https://api.opendota.com/api/constants/abilities). These are snapshots and can fall behind game updates.

Run `cargo test` and `cargo clippy --all-targets -- -D warnings`. To regenerate the app captures from the repository root, launch with `YAVA_SCREENSHOT=draft` or `YAVA_SCREENSHOT=meta`. Meta capture requires network access.
