# SteamProcessIdler — Technical Troubleshooting & Diagnostics Guide

This guide documents how **SteamProcessIdler** detects Steam libraries, satisfies **Discord Activity / Discord Quests**, enforces the **VAC & Anti-Cheat Safety Shield**, and isolates runtime files. It is structured for both end-users and automated tools or AI assistants diagnosing issues against the current codebase.

---

## 1. Architecture & File Locations Reference

SteamProcessIdler compiles to a single standalone x64 Windows executable (`SteamProcessIdler.exe`) operating in **dual mode** (`src/main.rs`):

- **GUI mode (default):** Cleans orphaned session directories in a background thread (`process_manager::cleanup_orphaned_sessions`) and launches the `eframe`/`egui` desktop interface.
- **Stub worker mode (`--stub <AppId> [--name "<Title>"]`):** Skips GUI initialization entirely and runs `stub_runner::run` (~2–4 MB RAM) inside an isolated session directory.

### Runtime Paths, Configuration, Cache & Logs

All persistent data and temporary session sandboxes live under `%LOCALAPPDATA%\SteamProcessIdler\`:

| Path | Module | Purpose |
| :--- | :--- | :--- |
| `%LOCALAPPDATA%\SteamProcessIdler\settings.json` | `src/settings.rs` | User preferences (`vac_shield_enabled`, `record_session_history`, `stop_idling_on_steam_game_start`, `favorite_app_ids`, `view_mode`, `sort_order`, auto-stop & planner intervals). |
| `%LOCALAPPDATA%\SteamProcessIdler\custom_games.json` | `src/overrides.rs` | Manual executable relative path overrides for library titles and custom games added via `+ Add Custom`. |
| `%LOCALAPPDATA%\SteamProcessIdler\history.json` | `src/history.rs` | Local lifetime statistics (`games` map and last 100 `recent_sessions`). Can be disabled or cleared in **Settings**. |
| `%LOCALAPPDATA%\SteamProcessIdler\discord_detectable.json` | `src/discord_detectable.rs` | Cached response from `https://discord.com/api/v9/applications/detectable` (24-hour TTL). |
| `%LOCALAPPDATA%\SteamProcessIdler\steam_api64.dll` | `src/process_manager.rs` | Cached copy of the 64-bit Steamworks client library sourced from the local Steam installation. |
| `%LOCALAPPDATA%\SteamProcessIdler\IconCache\` | `src/steam_scanner.rs` | Locally cached game icons (`.ico`, `.png`, `.jpg`). |
| `%LOCALAPPDATA%\SteamProcessIdler\BannerCache\` | `src/steam_scanner.rs` | Locally cached Grid View banners (`{AppId}.jpg`). |
| `%LOCALAPPDATA%\SteamProcessIdler\Sessions\<AppId>\` | `src/process_manager.rs` | Per-session isolated sandbox containing `session.pid`, nested executable subdirectories, stub binary copy, `steam_api64.dll`, and `steam_appid.txt`. |
| `%TEMP%\SteamProcessIdler_update.exe` | `src/updater.rs` | Temporary staging binary used during in-app hot-swap updates. |

### Logs & Live Inspection

- Release builds use `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` (`src/main.rs`) and **do not write a persistent log file to disk**.
- Operational status and error messages (launch failures, VAC/AC shield stops, duplicate process stops, update errors) are shown transiently in the search toolbar status area for 5 seconds.
- **To inspect a running session on disk:** open `%LOCALAPPDATA%\SteamProcessIdler\Sessions\<AppId>\` while idling to verify:
  1. `session.pid` contains the active stub PID.
  2. The nested directory structure and `.exe` filename match what Discord expects.
  3. Both `steam_api64.dll` and `steam_appid.txt` exist in the same working directory as the copied `.exe`.
- **For developer console output:** run a debug build via `cargo run` or execute tests with `cargo test -- --nocapture`.

---

## 2. How Steam & Discord Detection Works

### A. Steam Library Discovery & Playtime Registration

1. **Installation & account discovery (`src/steam_scanner.rs`):**
   - Reads `HKCU\Software\Valve\Steam\SteamPath` (fallback: `C:\Program Files (x86)\Steam`).
   - Scans `userdata\<AccountId>\config\localconfig.vdf` sorted by most recently modified account first (multi-account support), plus `sharedconfig.vdf`, `libraryfolders.vdf`, and `steamapps\appmanifest_*.acf`.
   - Parses binary KeyValues1 `appcache\appinfo.vdf` (format versions `v26`–`v29`, including Valve's string table) to extract `type == "game"`, `name`, `installdir`, `clienticon`, Windows `config -> launch` executables, and VAC/anti-cheat metadata.
2. **In-Game status registration (`src/stub_runner.rs`):**
   - Each stub writes `steam_appid.txt` containing the numeric `AppId` in its working directory, dynamically loads `steam_api64.dll` via `libloading`, and invokes `SteamAPI_Init()`.
   - When the session stops, `SteamAPI_Shutdown()` is called on graceful exit or the process tree is terminated via `taskkill /F /T /PID` followed by sandbox cleanup.

### B. Discord Activity & Discord Quests Detection

Discord requires **both** of the following to recognize a running process and credit **Discord Quests**:

1. **A valid Win32 window handle (`HWND`) with an active message loop (`src/stub_runner.rs`):**
   - A headless console process with no window is ignored by Discord's process detector.
   - `stub_runner::run` registers `SteamProcessIdlerStubClass`, creates a `1280x720` `WS_OVERLAPPEDWINDOW` with `WS_EX_TOOLWINDOW` off-screen at `(-32000, -32000)` using the game title, shows it with `SW_SHOWNOACTIVATE` (no taskbar button, no focus stealing), and pumps `GetMessageW` / `DispatchMessageW`.
2. **A process full-path suffix matching Discord's detectable application database (`src/discord_detectable.rs`):**
   - Discord matches running Windows processes case-insensitively against entries in `https://discord.com/api/v9/applications/detectable`.
   - When an entry specifies only a filename (e.g., `cs2.exe`), any directory ending in `\cs2.exe` matches.
   - When an entry specifies a **relative path with parent subdirectories** (e.g., `zenlesszonezero game/zenlesszonezero.exe`), Discord requires the full executable path on disk to end with that exact relative subdirectory and filename (`...\zenlesszonezero game\zenlesszonezero.exe`).

---

## 3. Why Launchers or Missing Subdirectories Break Discord Quests

### Root Cause

Many modern PC games distributed on Steam start through a **third-party launcher** or store the real game binary in a **nested subdirectory**:

- **Zenless Zone Zero (`AppID 4162040`):** Steam's `appinfo.vdf` only lists the HoYoPlay launcher (`HYP.exe`). Discord's detectable database requires `zenlesszonezero game/zenlesszonezero.exe`. Running `HYP.exe` shows as in-game on Steam, but **Discord ignores it and Quest progress stays at 0%**.
- **Honkai Impact 3rd (`AppID 1671200`):** Discord requires `honkaiimpact3rd/bh3.exe`. If the stub runs as `...\Honkai Impact 3rd\BH3.exe` (missing the `honkaiimpact3rd` directory name), Discord will not match it.
- **Wuthering Waves (`AppID 3513350`):** Discord expects `wuthering waves game/client/binaries/win64/client-win64-shipping.exe` (or `wuthering waves.exe`), not a launcher binary.
- **Counter-Strike: Source (`AppID 240`):** Shares `hl2.exe` with other Source titles; Discord disambiguates it via `counter-strike source/hl2.exe`.

### How SteamProcessIdler Resolves This Automatically

1. **Steam SKU priority (`src/discord_detectable.rs`):** Matches games against Discord's `third_party_skus` (`distributor == "steam"`) first before falling back to non-launcher filename matching.
2. **Launcher & utility filtering (`is_launcher_or_utility_exe` in `src/steam_scanner.rs`):** Penalizes and skips known launchers, installers, updaters, crash reporters, and redistributables (including `HYP.exe`, `*launcher*`, `start_protected_game.exe`, `ffxivboot*.exe`, `glyphclientapp.exe`, `setup`, `unins`, `bootstrap`, `updater`, `patcher`, `pbsvc.exe`, etc.) as well as Discord entries flagged `is_launcher: true`.
3. **Subdirectory suffix verification (`select_best_discord_executable`):**
   - Checks whether any non-launcher Steam executable combined with `install_dir` already satisfies a Windows non-launcher entry in Discord's database.
   - If not (e.g., Steam only provides `HYP.exe` or lacks a required parent directory), automatically selects the highest-scoring normalized relative path from Discord (stripping Discord's `>` prefix, converting `/` to `\`, and preserving all nested subdirectories).
   - **User overrides are always respected:** if you configured a manual path (`has_custom_override == true` or a custom game in `custom_games.json`), enrichment keeps your custom path intact while updating `default_executable` so **Reset to Default** restores the optimal Discord-compatible path.
4. **Nested sandbox creation (`resolve_session_paths` in `src/process_manager.rs`):**
   - Validates relative paths via `validate_relative_path` (blocks drive prefixes, UNC paths, `..` traversal components, and illegal Windows characters while allowing valid dots in names like `oh...sir!`).
   - Avoids duplicating `install_dir` when the first subdirectory segment already matches it (case-insensitively).
   - Creates all nested subdirectories under `%LOCALAPPDATA%\SteamProcessIdler\Sessions\<AppId>\`, verifies canonical sandbox boundaries (`canonicalize` + `starts_with`), and places the stub `.exe`, `steam_api64.dll`, and `steam_appid.txt` inside the target subdirectory.

### Fixing a Game Manually (If Discord Still Doesn't Credit a Quest)

1. **Verify the `DC` badge and executable path:** Click a game card to open **Game Details** and inspect **Executable Path** (or click the pencil **Edit** icon). Confirm it is not pointing to a launcher `.exe` and includes any required subdirectory.
2. **Override the relative path:**
   - Click the pencil **Edit** icon on the game card.
   - Enter the exact relative path expected by Discord (for example: `ZenlessZoneZero Game\ZenlessZoneZero.exe` or `Binaries\Win64\Game-Win64-Shipping.exe`).
   - Click **Save** (stored in `%LOCALAPPDATA%\SteamProcessIdler\custom_games.json`).
   - To revert to automatic detection later, open **Edit** and click **Reset to Default**.
3. **Force-refresh the Discord detectable cache:** Discord updates its quest list regularly, while `discord_detectable.json` is cached for 24 hours. Delete `%LOCALAPPDATA%\SteamProcessIdler\discord_detectable.json` and restart SteamProcessIdler to download the latest list immediately.
4. **Check Discord client settings:**
   - Ensure Discord desktop client is running (not web browser only).
   - Enable **User Settings -> Activity Privacy -> Share your detected activity with others**.
   - Confirm the quest is accepted in **Discover -> Quests** before starting the 15+ minute session.
   - If using **Auto-Stop** or **Queue**, SteamProcessIdler automatically adds a **+45 second buffer** when the configured duration is at least 15 minutes (`>= 900,000 ms`) so Discord registers the full playtime window.

---

## 4. VAC & Anti-Cheat Safety Shield (`src/process_guard.rs` & `src/steam_scanner.rs`)

### Three-Layer Detection

1. **Steam metadata (`appinfo.vdf`):**
   - **VAC (`VAC` badge):** Reads `common -> category -> 8` / `category_8 == "1"` directly from Steam metadata (deterministic).
   - **Third-Party Anti-Cheat (`AC` badge):** Heuristic scan of `common`, `config -> launch`, `extended`, and `depots` for 12 signatures (`easyanticheat`, `battleye`, `vanguard`, `ricochet`, `eac_launcher`, `gameguard`, `xigncode`, `equ8`, `fairfight`, `ace-base`, `anticheat`, `denuvo`) and Steamworks EAC DepotID `1826330`.
2. **Local install folder check:** Shallow directory check inside Steam libraries for `EasyAntiCheat`, `EasyAntiCheat_EOS`, `BattlEye`, `GameGuard`, or `XIGNCODE`.
3. **Real-time Win32 process monitor (`CreateToolhelp32Snapshot`, ~1.5s interval):**
   - Excludes the main app PID and all active stub PIDs (`own_pids`) to avoid self-detection.
   - Monitors 11 anti-cheat service executables: `easyanticheat.exe`, `easyanticheat_eos.exe`, `beservice.exe`, `battleye.exe`, `vgk.exe`, `vgc.exe`, `ace-tray.exe`, `sguard64.exe`, `gamemon.des`, `xhunter1.exe`, `equ8_conf.exe`.
   - Also monitors whether the real game executable of any known library title is running externally.

### Shield States & Blocking Behavior

| Top Bar Badge | Meaning & Effect |
| :--- | :--- |
| `VAC/AC Shield: Active` (Green) | Shield is enabled and no active anti-cheat or real protected game is detected. |
| `VAC/AC Shield: Locked (Game Active)` (Orange) | An anti-cheat service or real VAC/AC-protected game is currently running. Launching VAC/AC-tagged titles is blocked, running VAC/AC stubs are auto-stopped, and an active queue running a VAC/AC game is stopped. Non-VAC/AC titles can still run unless `stop_idling_on_steam_game_start` is enabled. |
| `VAC/AC Shield: Disabled` (Red, clickable) | Shield was manually turned off in **Settings** (requires confirmation modal). Duplicate-process protection still remains active. |

### Common Shield Troubleshooting

- **Shield stays `Locked (Game Active)` even when no game is open:** Kernel anti-cheat services that stay resident after boot—most commonly **Riot Vanguard (`vgk.exe` / `vgc.exe`)** or **ACE (`ace-tray.exe` / `sguard64.exe`)**—trigger the lock for VAC/AC-tagged titles. Exit Vanguard from the system tray (or only idle non-VAC/AC games while it is running).
- **"Duplicate Process" modal blocks launch:** A real process with the exact same `.exe` filename is already running outside SteamProcessIdler (or a leftover process wasn't closed). Close the real game or terminate the conflicting process in Task Manager.
- **All sessions stop when starting any Steam game:** Check **Settings** for **Stop idling when a real Steam game starts** (`stop_idling_on_steam_game_start`).

---

## 5. General Issues & Quick Fixes

### Steam Does Not Show "In-Game" Status

1. Confirm the official **Steam desktop client** is running and logged into an account that **owns** the game (or has access via Family Sharing / Free-to-Play).
2. Verify `steam_api64.dll` was located and copied into `%LOCALAPPDATA%\SteamProcessIdler\steam_api64.dll`:
   - `ensure_steam_api_dll` searches in order: `%LOCALAPPDATA%\SteamProcessIdler\`, the folder containing `SteamProcessIdler.exe`, `<SteamPath>\`, `<SteamPath>\bin\`, and up to 4 levels deep inside `<SteamPath>\steamapps\common\`.
   - If you have zero games installed on Steam and Steam's own root/bin folders do not contain `steam_api64.dll`, place a legitimate 64-bit `steam_api64.dll` next to `SteamProcessIdler.exe` or inside `%LOCALAPPDATA%\SteamProcessIdler\`.
3. Confirm the session's `steam_appid.txt` inside `%LOCALAPPDATA%\SteamProcessIdler\Sessions\<AppId>\...` contains the correct numeric Steam `AppId`.

### Library Is Empty or Missing Recently Added Games

1. Click the compact **Refresh Library** reload button next to the List/Grid view switcher.
2. Newly purchased or newly added Free-to-Play games may not be written to `appcache\appinfo.vdf` or `localconfig.vdf` until Steam syncs or restarts. Restart the Steam client, then refresh the library.
3. Verify the registry key `HKCU\Software\Valve\Steam\SteamPath` points to your active Steam installation directory.

### Leftover Session Folders or "Failed to copy host executable"

- On every launch, `cleanup_orphaned_sessions()` inspects `%LOCALAPPDATA%\SteamProcessIdler\Sessions\<AppId>\session.pid` using `tasklist` and deletes dead session folders automatically.
- If a copy error occurs because an old stub `.exe` is still locked:
  1. Open **Task Manager** and end any lingering stub process matching the game's `.exe` name.
  2. Delete `%LOCALAPPDATA%\SteamProcessIdler\Sessions\<AppId>\` manually and relaunch.

### Windows Defender / Antivirus Alerts

- Because `SteamProcessIdler.exe` is an unsigned open-source binary that copies itself into `%LOCALAPPDATA%\SteamProcessIdler\Sessions\<AppId>\` under a game's `.exe` name and spawns a hidden off-screen Win32 window, heuristic scanners may occasionally flag it.
- You can inspect the entire Rust source code in `src/` and compile your own binary locally using `cargo build --release`.
