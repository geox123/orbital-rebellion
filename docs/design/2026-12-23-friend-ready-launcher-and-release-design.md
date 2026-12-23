# Friend-Ready Launcher Menu, Staging Lobby & One-Click GitHub Release Design

- **Date:** 2026-12-23
- **Repository:** `geox123/orbital-rebellion` (baseline HEAD `29382dd`)
- **Sizing:** **A project** (multiple coordinated changes across `crates/engine`, `crates/game`, packaging scripts, CI release automation, and `README.md` that ship together as `v0.1.0`)

---

## 1. Intent & Why

*Orbital Rebellion* now has all twelve foundation slices (`#2`–`#13`) working end-to-end: traversal, combined-arms **Tactical Frame** combat, **Field Grafting**, **Knox** inside a **Lantern Core**, **Barn Hangar** refit persistence, Solo Story Mode with the **Prototype Frame**, the *Coastal Star-Fort* climax, and a 2–4 player netcode layer (`HostSessionCore` / `ClientSessionCore` over UDP and Steam P2P relay).

However, a friend cannot currently play it without cloning the repository, installing Rust, running Cargo with CLI flags, and immediately dropping into a live match whose tickets are already bleeding with no way to switch to **Orbital Crown** or fire weapons as a remote client. This design makes the game shareable directly through **GitHub Releases**: download one Windows `.zip`, unzip it, double-click `orbital-rebellion-game.exe`, land on a live 3D **Barn Hangar** Title Screen, invite or join a friend via Steam Friends or a copy/paste Room Code, pick faction and starting **Chassis** in a **Pre-Match Staging Lobby**, and deploy together into *Concord Valley*.

---

## 2. Goals, Non-Goals, and Anti-Goals

### Goals
- **Live 3D Title Screen (`Barn Hangar`):** Booting with no gameplay CLI flags loads the **Barn Hangar** **Sector** with a gentle orbiting camera and clean overlay controls:
  - `Solo Story Mode` (continues or starts the Story campaign in the **Prototype Frame**)
  - `Multiplayer Skirmish` (opens the Host / Join panel)
  - `Barn Hangar Foundry` (opens the persistent refit bay and loadout UI)
  - `Practice Sectors` (direct solo entry to *Colonial Courtyard*, *Concord Valley*, or *Coastal Star-Fort*)
  - `Quit`
- **In-Match Pause Menu (`[Esc]`):** Releases cursor lock and exposes `Resume`, `Copy Room Code` (when hosting/joined online), `Return to Title`, and `Quit` without requiring console kills or keyboard shortcuts.
- **Zero-CLI Friend Connection:**
  - **1-Click Steam Friends List** when the Steam desktop client is running (reads `Friends::get_friends` via `steamworks`), with **both**:
    - **Rich Presence 1-Click Join** (sets *Orbital Rebellion* Rich Presence metadata so friends hosting a session appear as **Joinable** even on shared dev AppID `480`, plus `GameRichPresenceJoinRequested` handling), and
    - **Host "Invite Friend" button** (`invite_user_to_game`) inside the Multiplayer / Lobby panel.
    - Keep `SteamServerTransport` on `AccessPermission::Public` so non-friends with a valid Room Code can still join. Graceful offline fallback if Steam is not running.
  - **Copy/Paste Room Code** encoding either a Steam P2P Host ID (`ORB-XXXX-XXXX-XXXX`) or a local/direct UDP endpoint (`LOC-...` / `ip:port`), plus a small `127.0.0.1` local test toggle for solo two-window verification.
- **Pre-Match Staging Lobby (`StagingLobby` phase):** Before *Concord Valley* tickets begin bleeding, connected **Pilots** (up to `MAX_HUMAN_PLAYERS = 4`) wait in a synchronized lobby where each player can:
  - Choose faction: **Continental Militia** (Co-Op together) or **Orbital Crown** (Head-to-Head PvP).
  - Choose starting **Tactical Frame** from the faction's four standard variants (`Minuteman` / `Ranger Courier` / `Ironwall Sapper` / `Longhunter Rifleman` for Militia; `Vanguard` / `Spectre` / `Aegis` / `Arbalest` for Crown), or bring their active **Barn Hangar** refit loadout when aligned with Militia.
  - Toggle `Ready`.
  - Host triggers `Deploy to Concord Valley`.
  - Room Code remains live during an active match so a friend can join or rejoin mid-match.
- **Remote Client Combat & Faction Parity:** Extend `NetInputFrame` and host simulation dispatch so remote clients can fire, reload (both **Frame** and on-foot **Pilot** weapons), block with shields, and perform **Field Grafting**; spawn at their chosen faction's pad alongside their chosen starting **Chassis**; capture **Sector** points for their faction; participate in full PvP + Co-Op combat with no friendly fire; respawn on foot at their faction pad with a fresh **Frame** cooldown when downed; and see faction-accurate HUD indicators. Keep `HostSessionCore`'s lightweight flat-ground `integrate_movement()` for remote **Pilots** in `v0.1.0` (deferring full multi-**Pilot** Rapier wall-run/grapple physics to `v0.2`).
- **Standalone Executable Resolution:** Update `AssetPaths::resolve()` so `assets/` and `saves/` resolve relative to `std::env::current_exe()`'s directory (falling back to CWD and `env!("CARGO_MANIFEST_DIR")` for `cargo run`), ensuring double-clicking a shortcut or `.exe` from any working directory works.
- **One-Click GitHub Release Packaging:**
  - Local script `scripts/package_release.ps1` producing `OrbitalRebellion-v0.1.0-win64.zip` outside `target/`, bundling `orbital-rebellion-game.exe`, `steam_api64.dll`, `steam_appid.txt` (`480`), `assets/`, and `HOW_TO_PLAY.txt`, then pruning `target/release/{deps,incremental}` to stay under the disk budget.
  - GitHub Actions workflow `.github/workflows/release.yml` building and attaching the Windows `.zip` automatically on pushed `v*` tags.
  - Top-of-`README.md` Download & Friend Quickstart section pointing directly to GitHub Releases.

### Non-Goals
- Full multi-**Pilot** Rapier collision, wall-running, and grapple physics refactor inside `HeadlessSimulation` (deferred to `v0.2`; `v0.1.0` keeps `HostSessionCore`'s lightweight flat-ground `integrate_movement()` for remote **Pilots** while adding full combat/action dispatch).
- Public matchmaking or global server browser over shared dev AppID `480` (crowded with unrelated test builds).
- macOS or Linux binaries in `v0.1.0`.
- Dedicated headless cloud servers (Host-as-server P2P via Steam relay covers 2–4 player sessions).
- New paid 3D models or audio assets (zero Meshy/Tripo spend).
- Overhauling gameplay balance, story beats, or the existing *Coastal Star-Fort* finale.

### Anti-Goals
- **Broken standalone `.zip`:** Missing `steam_api64.dll`, missing `steam_appid.txt`, or panics caused by `CARGO_MANIFEST_DIR` fallback when unzipped on a friend's PC.
- **Hard crash without Steam:** Double-clicking the `.exe` with Steam closed must boot smoothly into the Title Screen with UDP/local play and offline modes intact.
- **Mandatory CLI flags** for any normal player flow.
- **Regressing developer/CI CLI flags:** `--smoke-test-frames`, `--sector`, `--mode`, `--net-host`, `--net-join`, `--net-steam-host`, and `--net-steam-join` must continue to bypass the Title Screen and launch directly.
- **Half-wired multiplayer:** Remote clients unable to shoot, reload, shield-block, graft, or play **Orbital Crown**.
- **Disk budget breach:** `target/` exceeding `3.00 GB` after local packaging.

---

## 3. Constraints

- **Headless Engine Boundary (`ADR 0001` / `AGENTS.md`):** `crates/engine` must never depend on `wgpu`, `winit`, `egui`, `kira`, `renet_steam`, or `steamworks`. All `StagingLobby` state, Room Code parsing/formatting, faction rules, and input/snapshot protocol structs live in `crates/engine`.
- **Disk Budget (`AGENTS.md`):** Keep `target/ < 3.00 GB` and leave `[profile.dev]` untouched in `Cargo.toml`.
- **Test Runner:** Verify engine and workspace tests with `cargo nextest run --workspace` (doctests via `cargo test --workspace --doc`) and `cargo clippy --workspace --all-targets -- -D warnings`.
- **Domain Vocabulary (`GLOSSARY.md`):** All new code identifiers, UI copy, `HOW_TO_PLAY.txt`, and `README.md` text use canonical terms: **Tactical Frame** / **Frame** / **Chassis**, **Pilot**, **Lantern Core** / **Knox**, **Field Grafting**, **Infantry**, **Barn Hangar**, **Sector**, **Continental Militia**, **Orbital Crown**, **Crown Ring**, **Prototype Frame**.
- **Asset Budget:** Zero Meshy or Tripo API credit spend.

---

## 4. Approaches Considered

| Approach | Summary | Pros | Cons | Verdict |
| :--- | :--- | :--- | :--- | :--- |
| **1. Headless `StagingLobby` + Unified 3D App Shell + Script & CI Release** | Add `StagingLobby` phase and Room Code/combat-input extensions in `crates/engine`, build the live 3D Title/Lobby/Pause UI in `crates/game`, and ship both `scripts/package_release.ps1` and `.github/workflows/release.yml`. | Keeps `ADR 0001` cleanly testable headless; zero extra binaries; friend downloads one `.zip` and immediately gets live 3D **Barn Hangar**, Co-Op/PvP lobby, and full combat parity; local script yields `v0.1.0` immediately while CI automates future tags. | Larger single cohesive milestone across engine, game UI, and packaging. | **Chosen** |
| **2. `ISteamMatchmaking`-Only + Cloud-Only CI** | Rely on Steam lobbies and only trigger builds via GitHub Actions tags. | Smaller local script footprint. | Still hits noisy dev AppID `480` public lobbies, doesn't guarantee a clean local `v0.1.0` test archive before tagging, and risks Steam-absent friction. | Rejected |
| **3. Separate 2D Launcher Executable** | Ship a small standalone launcher binary that spawns `orbital-rebellion-game.exe` with CLI flags. | Isolates UI code from the main game loop. | Two binaries to package/antivirus-flag, no live 3D **Barn Hangar** backdrop, harder mid-match return-to-title and Pause Menu flow, and CLI flag plumbing remains brittle. | Rejected |

---

## 5. User Decisions (As Decided)

1. **Distribution channel:** Share playable Windows builds through **GitHub Releases** on `geox123/orbital-rebellion` (with download instructions in `README.md`).
2. **Launcher & lobby flow (Option A):** Live 3D **Barn Hangar** Title Screen (`Solo Story Mode`, `Multiplayer Skirmish`, `Barn Hangar Foundry`, `Practice Sectors`), **1-click Steam Friends** + **Copy/Paste Room Code** (plus small `127.0.0.1` test toggle), and a **Pre-Match Staging Lobby** where players can play Co-Op (**Continental Militia**) or switch to **Orbital Crown** for PvP, pick their starting **Tactical Frame** (or custom Hangar refit), and rejoin mid-match with the same Room Code.
3. **Architecture & release strategy (Approach 1):** Headless `StagingLobby` in `crates/engine`, unified 3D app shell in `crates/game`, and both `scripts/package_release.ps1` (immediate `v0.1.0` release) and `.github/workflows/release.yml` (automated `v*` tag releases).
4. **PvP & Co-Op combat rules (`v0.1.0`):** Full PvP and Co-Op damage across opposing factions (**Continental Militia** vs. **Orbital Crown**) with **friendly fire disabled**. Enemy **Infantry** and AI **Frames** target opposing human **Pilots** and **Frames**. Downed **Pilots** respawn on foot at their faction pad after a respawn timer with a fresh **Frame** cooldown.
5. **Multiplayer movement vs. combat scope (`v0.1.0`):** Keep `HostSessionCore`'s lightweight flat-ground `integrate_movement()` for remote **Pilots** rather than refactoring `HeadlessSimulation` for full multi-**Pilot** Rapier physics right now; add authoritative per-player **Frame** and **Pilot** weapon fire, reload, shield block, and **Field Grafting** dispatch.
6. **Steam Friends integration & privacy (`v0.1.0`):** Support both **Rich Presence 1-click Join** and a **Host "Invite Friend" button**, while keeping `SteamServerTransport` on `AccessPermission::Public` so anyone with a Room Code can still join.

---

## 6. Designer / Builder Calls (Proposed Defaults)

These defaults settle key cross-cutting details so implementation is unambiguous:

1. **Single shared lazy `Option<SteamClient>`:**
   Initialize Steam at most once inside `crates/game` (wrapped in `Option<SteamClient>`) only when the user opens the Multiplayer panel, clicks a Steam Friends/Host action, or passes `--net-steam-*`. If Steam is not running, show a clear non-fatal status notice ("Steam offline — use Room Code / Local UDP") and keep every other mode working. Do not crash or retry in a tight loop on every frame.
2. **Self-describing Room Code format (in `crates/engine`):**
   - **Steam P2P Relay:** `ORB-XXXX-XXXX-XXXX` encoding the 64-bit host `SteamId` in unambiguous Crockford Base32 (no `I`, `L`, `O`, `U`) with a compact integrity checksum so typos are caught cleanly before dialing Steam.
   - **Local / Direct UDP:** `LOC-<addr>` (or direct `ip:port` paste, e.g., `127.0.0.1:27015`). Room Code parser accepts trimmed, case-insensitive strings and strips accidental whitespace. Multi-PC internet play uses Steam P2P relay as the primary transport; `LOC-<addr>` remains loopback (`127.0.0.1`) for local two-window testing (`HostNetSession::bind_loopback` / `ClientNetSession::connect_loopback`), with no LAN broadcast/UPnP discovery required in `v0.1.0`.
3. **Session phase & transition rules (`StagingLobby` -> `ActiveMatch`):**
   - When a host starts a Multiplayer room, `HostSessionCore` enters `MatchPhase::StagingLobby`. *Concord Valley* simulation time and ticket bleed stay paused until the host clicks `Deploy to Concord Valley`.
   - Remote clients joining during `StagingLobby` appear immediately in the lobby roster, pick faction/Frame, and mark `Ready`. Host can deploy with 1–4 players (solo host warning only if no clients yet, not a hard block, so testing works smoothly).
   - Remote clients joining during `ActiveMatch` (mid-match rejoin) receive the active snapshot immediately and spawn directly at their faction pad using their last-selected faction/Frame (or default **Continental Militia** / `Minuteman` if new).
4. **Faction spawn pads, starting **Frame**, and `Prototype` clamp:**
   - **Continental Militia** pad: `(-68.0, 0.2, 0.0)` (West staging apron in *Concord Valley*).
   - **Orbital Crown** pad: `(62.0, 0.2, 0.0)` (East staging apron in *Concord Valley*).
   - Each human **Pilot** deploys beside their chosen starting **Tactical Frame** loaded with that player's own **Lantern Core**.
   - **Prototype Frame** (`FrameModelKind::Prototype`) is strictly Story-Mode exclusive; if a player's **Barn Hangar** loadout or packet requests `Prototype` in Multiplayer Skirmish, the host clamps it to `FrameModelKind::Minuteman`.
   - **Barn Hangar** custom refit loadouts apply to Multiplayer when the player selects **Continental Militia** and matches that saved **Chassis** variant; switching to **Orbital Crown** uses that Crown variant's factory-new baseline loadout.
5. **`NetInputFrame` combat, damage, respawn & parity (`v0.1.0`):**
   - Extend `NetInputFrame` in `crates/engine/src/net.rs` with:
     - `fire: bool`
     - `reload: bool`
     - `shield_block: bool`
     - `graft: bool`
   - Keep `HostSessionCore::integrate_movement()` for remote **Pilot** locomotion in `v0.1.0` (avoiding a full multi-**Pilot** Rapier physics refactor), while routing both **Frame** and on-foot **Pilot** weapon fire, reload, shield block, and **Field Grafting** through authoritative host handlers per connected `PlayerId`.
   - Track per-player health, downed state, respawn timer, and fresh **Frame** cooldown inside `HostSessionCore` / snapshot state (`PlayerNetState`). Enforce **friendly fire off** (ignore damage between matching factions). Allow enemy **Infantry** and AI **Frames** to target opposing human **Pilots** and **Frames**, and deduct skirmish tickets on downs/kills following existing skirmish rules.
   - Add headless integration tests in `crates/engine/tests/net_skirmish.rs` verifying remote faction choice, lobby-to-deploy ticket freeze, remote **Frame**/on-foot **Pilot** fire + zone capture, PvP damage with friendly fire blocked, and pad respawn with fresh **Frame** cooldown.
6. **Boot behavior & CLI backward compatibility:**
   - Launching with **no** `--sector`, `--mode`, `--net-*`, or `--smoke-test-frames` gameplay overrides enters `AppScreen::TitleMenu` on the live **Barn Hangar** backdrop (note: passing **only** `--smoke-test-frames 5` renders 5 frames of the live Title Screen and exits `0`, giving CI/local smoke tests coverage of the new default entry screen).
   - Passing any of `--sector`, `--mode story`, `--net-host`, `--net-join`, `--net-steam-host`, or `--net-steam-join` preserves direct-boot behavior so existing smoke tests and developer workflows keep working unchanged.
7. **Standalone `AssetPaths::resolve()` order:**
   1. `std::env::current_exe()?.parent()` if `<exe_dir>/assets/scenes/colonial_courtyard.glb` exists (standalone `.zip` / desktop shortcut case).
   2. Current working directory `.` if `assets/scenes/colonial_courtyard.glb` exists (`cargo run` / repo root case).
   3. `env!("CARGO_MANIFEST_DIR")/../../` fallback for local dev runs from subdirectories.
   Write `saves/barn_hangar_profile.ron` and `saves/story_campaign.ron` under `<root>/saves/` (creating the directory lazily on save), never crashing if it doesn't exist yet on first launch.
8. **Release `.zip` contents & disk cleanup (`scripts/package_release.ps1`):**
   - Builds `cargo build --release -p orbital-rebellion-game`.
   - Stages and zips to `../orbital-rebellion-releases/OrbitalRebellion-v<version>-win64.zip` (outside `target/` so `target/` stays clean) containing:
     - `orbital-rebellion-game.exe`
     - `steam_api64.dll` (discovered from `target/release/build/steamworks-sys-*/out/steam_api64.dll`)
     - `steam_appid.txt` (containing `480`)
     - `assets/` (complete runtime scenes, navmeshes, models, data RONs, shaders needed at runtime)
     - `HOW_TO_PLAY.txt` (plain-language controls, Steam Friends & Room Code quickstart, Co-Op/PvP lobby steps, troubleshooting note if Steam is offline)
   - Fails loudly if `steam_api64.dll` or any required scene `.glb` is missing.
   - Removes `target/release/deps` and `target/release/incremental` (or full `target/release` after copying artifacts if needed) so workspace `target/` remains `< 3.00 GB`.
9. **CI release workflow (`.github/workflows/release.yml`):**
   - Triggers on pushed tags matching `v*` (and `workflow_dispatch` for dry-runs).
   - Runs on `windows-latest`, executes `scripts/package_release.ps1`, verifies the archive contains `orbital-rebellion-game.exe`, `steam_api64.dll`, `steam_appid.txt`, `assets/`, and `HOW_TO_PLAY.txt`, and uploads `OrbitalRebellion-<tag>-win64.zip` to the GitHub Release.
   - **Initial `v0.1.0` publication is in scope:** once the build is verified locally, create and push the `v0.1.0` tag and publish the GitHub Release on `geox123/orbital-rebellion` (verifying the CI release workflow runs cleanly and the download link in `README.md` resolves).
10. **Cosmetic scene warning hygiene:** Keep existing `coastal_star_fort.glb` non-fatal `[scene] unknown grapple_anchor tag "ledge"` log out of scope unless trivial during testing.

---

## 7. Left to the Builder

- Exact `egui` visual styling, spacing, fonts, and palette accents on the Title Screen, Multiplayer panel, Staging Lobby columns, and `[Esc]` Pause Menu (matching the existing warm brass/parchment colonial HUD tone).
- Exact Title Screen **Barn Hangar** orbiting camera radius, elevation, FOV, and angular speed.
- Specific Crockford Base32 checksum bit-width and grouping separator logic for `ORB-XXXX-XXXX-XXXX` Room Codes (provided invalid/mutated strings return structured `Err`s covered by unit tests).
- Internal module boundaries (for example, `crates/game/src/menu_ui.rs` for Title/Lobby/Pause panels, `crates/engine/src/room_code.rs` or submodule inside `crates/engine/src/net.rs`).
- Exact layout and phrasing of `HOW_TO_PLAY.txt` and the top-of-`README.md` Download & Friend Quickstart block (following `GLOSSARY.md` terms).
