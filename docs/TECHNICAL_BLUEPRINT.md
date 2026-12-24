# Orbital Rebellion — Custom Rust Engine Design & Technical Blueprint (Approach A)

*Revision 6 — Local visual preview `v0.1.5`. [Mockup 07](mockups/07_third_person_7m_mech_gameplay.jpg) sets the rendering direction. Section 4B documents the current implementation. The roadmap and performance targets remain design goals.*

*Revision 2 — December 22, 2026. The project moved from Godot 4.8 to a custom Rust engine (`rustc 1.96.0`).*

---

## 1. Intent, Goals, Non-Goals & Anti-Goals

### Intent & Why
Bring the [*Orbital Rebellion* concept archive](../README.md#concept-archive) to life—agile *Titanfall*-style FPS gunplay, **7m original Bandai-safe tactical mechs** (*Minuteman Mk.III* vs. *Royal Dragoon*), **Knox's portable brass "Lantern" AI Core**, *Battlefield*-style combined-arms switching, an **Appalachian hollow vs. gilded Orbital Crown** world, and the headless one-armed **"Last Shooting" sacrifice finale**—on top of a **lean, zero-bloat custom Rust engine** that you and your friend own 100%.

### Goals
- **Rock-solid performance:** Target **60–120 FPS at 1080p** on the audited development PC (`AMD Radeon 780M` integrated GPU, `15.3 GB` shared RAM).
- **Tight disk footprint:** Keep `target/` **under ~2.5–3 GB** inside the PC's `30.0 GB` free disk space via disk-safe Cargo profiles.
- **Zero third-party engine bloat or churn:** Small, pinned, mutually compatible crate graph (~12–15 direct dependencies), zero hidden GUI scene black boxes, zero royalties, zero breaking framework rewrites every quarter.
- **Smooth 2-friend workflow:** Use **Blender 5.2 LTS** *(already installed)* as the visual level/asset editor via `.glb` exports + `extras` JSON tags + `F5` live hot-reload, so both friends can build worlds, weapons, and mechs comfortably.
- **Co-op combined arms:** **2–4 player online co-op + 24v24 AI bots** over zero-port-forwarding P2P networking (Steam relay) with instant possession switching between pilots and 7m frames.

### Non-Goals
- Building a standalone general-purpose GUI game/level editor (Blender 5.2 + in-game `egui` `F1` debug inspector cover our needs).
- 64-human-player dedicated-server MMO matchmaking or anti-cheat in v1.
- Photorealistic raytraced global illumination, Nanite-style micropolygon streaming, or organic facial lip-sync animation.

### Anti-Goals (Would Count As Failure Even If It Compiles)
- Pulling in a 300-crate engine framework monolith that bloats `target/` past 10+ GB and recreates third-party engine lock-in.
- Mixing duplicate versions of `wgpu`, `winit`, or `glam` inside the dependency tree.
- Blocking level, story, or mech-art iteration behind raw hardcoded Rust vertex arrays instead of fast `.glb` + `.wgsl` hot-reloading.

---

## 2. Approaches Considered & Decision

| Approach | Summary | Tradeoffs | Decision |
| :--- | :--- | :--- | :--- |
| **Approach A — Zero-Framework Custom Rust Micro-Engine** | ~15 focused direct crates (`winit`, `wgpu`, `hecs`, `rapier3d`, `rerecast`+`polyanya`, `gltf`, `kira`, `egui`, `renet`+`steamworks`), own `main()` loop, custom WGSL forward renderer. | **Highest performance & ownership**, tiny binary & `target/`, zero framework churn. Costs upfront renderer/IK/netcode plumbing (~2–4 months of core engine work). | **CHOSEN** |
| **Approach B — Stripped-Down Code-Only `Bevy 0.20`** | Pure Rust ECS framework with `default-features = false`, `avian3d`, `bevy_rerecast`, `lightyear`, `bevy_skein`. | Faster Day-1 co-op/glTF/shadows, but pulls ~300 transitive crates, heavy `target/` cache (8–12 GB), and frequent `0.2x` breaking churn. | Rejected (bloat/churn) |
| **Godot 4.8 / Unity `6000.5.0f1` GUI Engines** | Turnkey editors, physics, animation trees, and netcode. | Fastest path to a greybox, but introduces third-party engine runtime bloat and non-Rust scripting/build layers. | Rejected (user wants pure Rust, zero bloat) |

---

## 3. Host Hardware, Verified Crate Stack & Disk-Safe Cargo Profile

### Audited Development Machine
- **OS / CPU:** Windows, `AMD Ryzen 9 8945HS` (`8C / 16T`)
- **Memory / GPU:** `15.3 GB` usable system RAM (shared with iGPU), `AMD Radeon 780M` integrated RDNA 3 GPU
- **Free Disk:** `30.0 GB` free on `C:`
- **Installed Toolchain:** **`rustc 1.96.0`** / **`cargo 1.96.0`** (`x86_64-pc-windows-msvc` + `wasm32-unknown-unknown`), **`Blender 5.2 LTS`**

### Verified Mutually Compatible Direct Dependencies (`Cargo.toml`)

Every version below is pinned specifically to prevent duplicate `wgpu`, `winit`, `rerecast`, or `glam` copies in the dependency graph:

| Crate | Pinned Version | Role | Compatibility / Trap Notes |
| :--- | :--- | :--- | :--- |
| `winit` | **`0.30.13`** | Windowing, raw mouse/keyboard, game loop | Pinned for `egui-winit 0.38.1` (`^0.30.13`). **Do not** use `0.31.0-beta`. |
| `wgpu` | **`30.0.2`** | Cross-platform Vulkan/DX12 GPU renderer | Pinned for `egui-wgpu 0.38.1` (`^30.0`). **Do not** jump to `31.0.1` yet (would pull duplicate `wgpu`). |
| `egui` / `egui-wgpu` / `egui-winit` | **`0.38.1`** | Barn Hangar UI, F1 dev inspector, tactical overlays | MSRV `1.95.0` (matches `1.96.0`), Rust edition `2024`. Enable `egui-wgpu` `features = ["winit"]` if using window helpers. |
| `glam` | **`0.33`** | Vectors, quaternions, `Mat4`, transforms | Pinned to match `rerecast` / `polyanya` (`^0.33`). **Do not** jump to `0.34.3` yet. |
| `hecs` | **`0.11.2`** | Ultra-lean, zero-bloat ECS world | Stores entities/components with tiny compile time and cache-friendly queries. |
| `rapier3d` | **`0.36.1`** | 3D physics, swept character controller, debris | Uses **`glamx` (`Pose` / `Vector`)**, not `nalgebra` `Isometry`. Queries run via **`BroadPhaseBvh::as_query_pipeline(...)`** (no persistent `QueryPipeline`!). |
| `rerecast` | **`0.5`** | Pure-Rust Recast navmesh baker | **Do not** pull `1.0.0` until `polyanya` updates past `^0.5.0`, or switch to custom A\*/funnel over `1.0.0`'s `PolygonNavmesh`. |
| `polyanya` | **`0.18.0`** (`features = ["recast"]`) | Optimal any-angle runtime pathfinding | Converts `rerecast 0.5` output directly via `RecastFullMesh` -> `Mesh` (`Mesh::path`, `Mesh::path_on_layers`). *(Note: crates.io `detour` is function hooking, **not** Recast Detour!)* |
| `gltf` | **`1.4.1`** | `.glb` meshes, nodes, transforms, `extras` JSON | Drives Blender 5.2 rigid mech hierarchies & level tag spawning. |
| `kira` | **`0.12.6`** | Spatial audio, adaptive stems, radio DSP | Supports layered combat tracks & filter effects for Knox's brass-lantern voice. |
| `bytemuck` | **`1.25.2`** | Zero-copy vertex/uniform buffer casting | `Pod` / `Zeroable` structs sent straight to `wgpu` buffers. |
| `image` | **`0.25.10`** | Texture decoding | JPEG surface maps and a Radiance HDR sky. |
| `png` | **`0.18.1`** | Smoke-test captures | Writes the final frame, including the HUD, when `ORBITAL_CAPTURE` is set. |
| `pollster` | **`1.0.3`** | Tiny blocking executor for `wgpu` init | Minimal alternative to pulling in `tokio` just for adapter/device creation. |
| `ron` + `serde` | **`0.12.3`** / **`1.0.230`** | Human-readable tuning & hangar loadout files | Weapons, limb HP, factions, and Knox dialogue lines live in Git-friendly `.ron` files. |
| `steamworks` + `renet` + `renet_netcode` + `renet_steam` | **`0.13.1`** / **`2.0.1`** / **`2.0.1`** / **`4.0.0`** | Zero-port-forwarding P2P co-op (Milestone 5) | `renet_steam 4.0.0` matches `steamworks 0.13.1`. Standalone (no Bevy!). Confirm single `renet` version via `cargo tree` when adding `renet_steam`. *(Optional direct UDP fallback: `quinn 0.11.12`.)* |

### Disk-Safe Cargo Profile (For `30.0 GB` Free Space on `C:`)

Because Windows MSVC stores debug symbols in external `.pdb` files inside `target/`, controlling `debuginfo` is the single biggest disk-budget lever:

```toml
[profile.dev]
opt-level = 0
debug = "line-tables-only" # Keeps filenames + line numbers for backtraces; shrinks .pdb files drastically

[profile.dev.package."*"]
opt-level = 2              # Fast Rapier physics, glTF parsing, and navmesh baking even in dev builds
debug = 0                  # Drop symbol tables on unchanged dependency crates to keep target/ under ~2–3 GB
```

---

## 4. Custom Engine Architecture & Art Direction

```mermaid
flowchart TD
    Main["winit Event Loop (60 Hz Fixed Sim + Interpolated Render)"]
    ECS["hecs World (Single Source of Truth)"]
    Net["Net Layer (renet + steamworks P2P Host/Client)"]
    Sim["Fixed Tick: Pilot KCC / Grapple / Weapon Ballistics"]
    Phys["rapier3d 0.36 (RigidBodySet + BroadPhaseBvh Queries)"]
    NavP["NavMap A: 1.8m Pilot (rerecast 0.5 + polyanya)"]
    NavM["NavMap B: 7.0m Mech (rerecast 0.5 + polyanya)"]
    AI["Knox AI Brain (Rust Enum HSM + Portable Lantern Core)"]
    Rig["Rigid glTF Hierarchy + Analytic Two-Bone IK (glam)"]
    Ren["wgpu 30 WGSL Renderer (Shadows / Reflections / Sky / Surfaces / FX)"]
    UI["HDR Resolve + egui 0.38 HUD & Hangar"]
    Audio["kira 0.12 (Adaptive Stems + Knox Radio Filter)"]

    Main --> Net
    Net --> ECS
    Main --> Sim
    Sim --> Phys
    Sim --> AI
    AI --> NavP
    AI --> NavM
    Sim --> Rig
    Rig --> Ren
    ECS --> Ren
    Ren --> UI
    ECS --> Audio
```

---

### A. Deterministic Fixed-Timestep Loop
- Accumulate frame delta `dt` (clamped at `0.1s` to prevent spiral-of-death) and step simulation at a **fixed `60 Hz` (`1/60s`)** tick.
- Store `prev_transform` and `curr_transform` on rendered entities and linearly/spherically interpolate (`lerp`/`slerp`) by `alpha = accumulator / FIXED_DT` during rendering for buttery 120+ FPS motion while keeping wall-running, grapple impulses, and `renet` co-op inputs deterministic.

---

Solo practice uses the [deployment screen](../crates/game/src/deployment.rs) and [Sector setup](../crates/game/src/practice.rs). Breach Yard takes the workshop from Colonial Courtyard and a row of five brick bays from Concord Valley. It preserves their authored coordinates and collision names. A reset reconstructs gameplay from the cached spawn and collider data. The renderer rewinds debris and reuses the meshes and fracture cuts already on the GPU or in memory. The [melee simulation](../crates/engine/src/sim/melee.rs) owns hit timing and follow-up input. [Impact feedback](../crates/game/src/impact.rs) consumes the resulting contacts. No multiplayer packet fields were added.

**Operation Millrace.** The [mission](../crates/game/src/millrace.rs) runs locally alongside the 60 Hz simulation. Its briefing and report suspend gameplay. Deployment reserves the Sapper pad, keeps the Valley squads and assigns the Militia to B. The four-minute clock replaces ticket victory. The [Arbalest](../crates/game/src/millrace/sentry.rs) checks the weapon arm and line of sight, tracks for 90 ticks and commits to its last aim for 30 ticks. At release the first obstruction on that ray determines whether the Sapper takes damage. The normal armor and shield rules apply.

The player must board the assigned Chassis, open a foundry bay, silence the gun and cover the crew from inside B. The [evacuation](../crates/game/src/millrace/crew.rs) advances only during Militia ownership with the Pilot aboard in the zone and no armed assault Frame inside B. Three unarmed figures follow the first breached bay to the east approach of the bridge. They are visual participants without combat hitboxes or zone weight. Routes clear the fixed architecture, but moving units or loose debris can intersect them. Every retry rebuilds the Sector. No campaign stage, salvage, network message or save format changes.

**Solo battlefield AI in v0.1.21.** The [Sector director](../crates/engine/src/sim/tactics.rs) assigns the numbered Concord spawners in rows of five. Two enemy squads and two Frames reassess their objective every 720 ticks. They prioritize the Pilot’s occupied zone, then lost territory, then neutral ground. The remaining units patrol or guard home. Player orders still redirect every friendly squad. In Millrace the mission controls deployment. One squad advances at the start. Two more move on the breach. The Vanguard and Spectre commit when the sentry goes offline. Destruction and disarmament persist between phases.

The [Infantry routes](../crates/engine/src/sim/infantry.rs) use sector-specific rally points and holding positions with the existing ground sweeps. [Rifle fire](../crates/engine/src/skirmish/fire.rs) resolves after movement. Soldiers within 20 metres of their squadmates rank targets from their shared center. The 42-metre range and obstruction checks run per shooter. Frame fire checks the first hit from the weapon wrist, including limb bounds and the occupied Chassis. Ejection and Core recall use current Knox ownership. The Star-Fort finale controls its own Prototype. Network matches retain host targeting, movement goals and packet formats.

**Solo command and control in v0.1.22.** [Knox](../crates/engine/src/sim/companion.rs) reviews threats every six ticks. The active posture sets the center of his search. An on-foot mark prioritizes one visible opponent for up to six seconds and selects Suppress. Every shot checks the first hit from the weapon, including the Pilot. Embark stops fire. [Squad orders](../crates/engine/src/sim/orders.rs) retask allies on a changed objective. The HUD reports living totals and how many are in the zone. Scripted mission waves and network messages keep their own rules.

**CPU rendering work in v0.1.22.** A [private worker pool](../crates/game/src/workers.rs) builds Frame equipment from snapshots alongside the Pilot and Infantry. Each Frame owns a reusable slot. [Upload staging](../crates/game/src/renderer/upload.rs) preserves the viewmodel prefix and draw order while copying independent ranges in parallel. Simulation, window events and GPU submission remain on the game thread. See the [controlled comparison](PERFORMANCE_ART.md#knox-and-cpu-workers-in-v0122).

**Solo mobility in v0.1.22.** The [drive controller](../crates/engine/src/sim/drive.rs) separates the launch impulse from sustained thrust. On the ground an initial dash commits to its direction. Continued input steers and brakes through the existing capsule sweep. The Spectre can also maintain lift after a held hop and uses overhead and ground probes. [Flight and dash tests](../crates/engine/tests/propulsion.rs) exercise a roof, ejection, a turn and a landing. [Free skirmish Frames](../crates/engine/src/sim/tactics/movement.rs) use their route, traffic and functioning shields. A [Spectre at its post](../crates/engine/src/sim/tactics/overwatch.rs) checks an elevated line of fire before lifting off. The [map study](TACTICAL_MAP_DESIGN.md) distinguishes changes in the game from proposed routes. The [mobility study](IBO_MOBILITY.md) gives lane timings and primary references.

**Spectre overwatch in v0.1.38.** After the normal volley and rifle support checks, a grounded Spectre at its post can [look for a firing angle](../crates/engine/src/sim/tactics/overwatch.rs). One upward capsule cast bounds all candidates. Try lower positions first, checking three-dimensional range and the ray from the projected shoulder to the target Core. During the climb the aiming arm follows the selected contact. The regular volley traces from the actual wrist and applies damage. A rejected plan spends no cooldown. The [director](../crates/engine/src/skirmish.rs) retains the presence of each faction from the capture calculation, so opposition on the post can interrupt a high climb. The [replay](../crates/game/src/showcase/overwatch.rs) uses real geometry at Foundry Mill with three custom posts and three combatants.

**Solo Frame dashes in v0.1.23.** The [drive controller](../crates/engine/src/sim/drive.rs) samples direction on a fresh Shift press. Air dashes combine yaw-relative movement with vertical input and normalize the result. With no movement keys held, the sight line supplies both yaw and pitch. The burst keeps its world direction while the Pilot aims. A separate air charge permits a reversal immediately after a ground launch. Two consecutive grounded ticks restore the charge. A flying Spectre can also dash again on cooldown. Multiplayer and on-foot movement retain their existing input rules.

**Frame reactions in v0.1.24.** The [solo evasion controller](../crates/engine/src/sim/tactics/evasion.rs) records the first hostile hit’s origin and objective. Each Frame waits 14–20 simulation ticks before choosing a lane. Follow-up rounds cannot reset that delay. The controller checks the swept volume for overhead and lateral clearance, nearby Frames for traffic and the landing point for support. The regular character controller resolves movement. The firing system still checks the first target from the weapon and applies its normal recovery time. The team order stays in effect throughout the maneuver. After landing, the Frame discards the old path and plans from its new position. A new order, stagger or weapon loss interrupts the maneuver. Scripted waves, network matches, Knox and occupied Frames retain their own movement logic.

**Coordinated combat in v0.1.25.** In free Concord Valley skirmishes, a [covering pair](../crates/engine/src/sim/tactics/formation.rs) shares a recent confirmed hit. The shooter holds its post. A teammate can move to a better angle within the capture radius. The controller staggers searches across six ticks and checks angle, distance, terrain, other Frames and a potential shot before committing. The pair has 150 ticks. A Frame already preparing a dodge finishes that maneuver before accepting a post. A changed order, disabled weapon, lost partner or target that has been captured, shut down or destroyed cuts the assignment short. The wrist trace still decides every shot. Frames with at most 38% hull or a disabled primary can instead pull back from the last source of incoming fire.

The [Infantry escort](../crates/engine/src/sim/infantry/escort.rs) uses slots behind a shield carrier on the opening approach. For up to two seconds the leader slows to 80% of Infantry pace. Grounded legs obstruct low rifle fire in either direction. A [melee rush](../crates/engine/src/sim/melee/bots.rs) reserves one attacker per target, commits to a fixed heading and resolves contact after all movement. Shared melee queries clip the attack against cover, respect friendly blockers and apply directional guarding. The [squad panel](../crates/game/src/pilot_hud.rs) reads current orders and actions. These behaviors leave mission and network rules separate.

**Escort turns in v0.1.26.** A carrier reserves a rifleman on each available side along the next route segment. A turn moves each position along an arc. The Frame checks that both positions stay within one running step, then checks again using the displacement after collision. It can aim its weapon within 45 degrees of the current heading while the legs stay planted on the same bearing. The follower uses a normal Infantry sweep. A detour costs the difference between the distance a marching rifleman would cover and actual progress toward the formation goal. After release, the rifleman can recover that distance at the existing 7.344 m/s running pace for up to four seconds at full speed. Retasking clears the allowance. The leader and the rest of the squad retain their normal movement rules.

**Infantry spacing in v0.1.27.** In ordinary solo Concord Valley battles, the [steering code](../crates/engine/src/sim/infantry/traffic.rs) takes a snapshot of living soldiers before anyone moves. It uses actual horizontal displacement on the last tick, including time spent waiting. When a route would bring two allies too close over the next half second, a rifleman can slow down, change heading or wait. A clear sweep to the following waypoint lets ranks pass around the same corner at different distances. Each actual step still needs a clear capsule sweep and ground underfoot. The same steering runs after a fall when troops scatter from destroyed cover. The shield escort and short moves to firing posts retain control of their assigned positions. No changes to replicated state or scripted objectives are required.

**Frame clearance in v0.1.28.** The same [steering snapshot](../crates/engine/src/sim/infantry/traffic.rs) includes grounded, operational Frames. A rifleman considers an approaching friendly Frame from any direction over 0.48 seconds. The clearance radius encloses both shin boxes through a turn, plus the Infantry radius and 7 cm for movement. The [shield cover test](../crates/engine/src/sim/infantry/escort.rs) uses the same dimensions. When a Frame parks on an assigned post, the soldier steps clear and can hold nearby inside the Capture Point. An intermediate waypoint cannot trigger that hold. Where another rifleman blocks a route, a slow sidestep with a clear sweep can break a queue. These are local movement decisions. Frame physics, network state, missions and Pilot input stay unchanged.

**Guard positions in v0.1.29.** Solo Concord Valley [home formations](../crates/engine/src/sim/infantry/guard.rs) split around the carrier or stagger across the bridge. Infantry check muzzle clearance when they stop and once a second while holding a post. The check uses the friendly movement snapshot while the director is detached, plus fresh world and shin tests. Orders and route invalidation discard the cached direction. The [shared coverage measurement](TACTICAL_MAP_DESIGN.md#covering-the-carrier-wings-in-v0129) casts back from common approach points so two parallel but separate sightlines cannot count as mutual support.

The moving Aegis gets an extra 80 cm for its stride. A rifleman who gives way near a moving Frame on the march can run to recover up to a metre of lost forward progress. The [animation regression test](../crates/game/src/showcase/boots.rs) runs in the game crate. It uses skinned boot triangles and standing Infantry capsules for one recorded approach. The engine keeps its simpler steering bounds and does not load rendering assets to evaluate a step.

**A change of orders in v0.1.30.** After the opening two seconds, changing a bot Frame’s objective starts a 25-second window for supporting the new move. Repeating the order preserves its original start time. In solo Concord Valley one shield carrier per faction can [match the column](../crates/engine/src/sim/infantry/escort.rs). Four or more moving riflemen on the same assignment must be within nine metres to join. The carrier can follow them out to twelve metres on a bend. It corrects the mean gap toward a three-metre lead over 2.5 seconds. The ordinary route, sweep, damage and walking speed still constrain the move. The other Frames can boost ahead.

[Return fire](../crates/engine/src/sim/tactics/counterfire.rs) runs after normal Frame targeting in free battles. A rifleman’s last clear shot records its tick, muzzle, impact and the victim’s objective. Death clears it. Reports must postdate the new order, be 8–90 ticks old, match the order and put the victim within 30 metres of the responding Frame. The shooter must remain within eight metres of the firing point and within weapon reach (45 metres). Escorts keep their shield facing along the route and use a 45-degree half-angle. Both the elevated sightline and the final weapon trace must reach that rifleman. Terrain, the Pilot, intervening units and grounded shins can stop a shot. A successful shot deals the usual bot quarter damage and uses the weapon interval with a minimum 0.4-second recovery. Enemy Frame engagements keep their 1.4-second recovery. Mission scripts and network matches retain their own targeting.

**Making room on a defended route in v0.1.31.** [Infantry traffic](../crates/engine/src/sim/infantry/traffic.rs) now checks the ground under descending Frames for a likely landing in the next 0.26 seconds. This uses measured vertical velocity and the configured Frame gravity. Horizontal travel still uses the existing relative velocity prediction. A moving or landing Minuteman gets 40 cm of additional stride clearance. The test for rifle fire against the shins stays unchanged.

At an objective, a soldier within 2.25 metres of the assigned post checks passing traffic even after the route has ended. A soldier still approaching the post faster than 2 m/s uses the normal route steering until arrival. The guard checks the first projected crossing of the post within the Frame’s lookahead, with a maximum trigger distance of 1.8 metres from the path. Waiting and eight candidate directions are scored against nearby soldiers and Frames. A sidestep needs a clear sweep and ground support. The guard retains the order and can move back as the lane clears. See the [replay and measurements](TACTICAL_MAP_DESIGN.md#landing-and-passing-at-the-mill-in-v0131).

**Replacing an assault pair in v0.1.32.** The [solo reserve decision](../crates/engine/src/sim/tactics/reserves.rs) runs with the director detached at the existing 720-tick interval. It uses the same test for an armed bot as the mission threat marker. A replacement overrides only one Frame destination. The riflemen keep their rows, and the released Frame takes the existing pathfinding, boost and covering fire code. A changed destination clears the old route. A repeated destination preserves it. Scripted waves supply their own counts and multiplayer retains its own director.

**Quick dash input in v0.1.32.** A keyboard press and release can fall between [fixed simulation steps](https://gafferongames.com/post/fix_your_timestep/). The desktop client [stores the axes](../crates/game/src/dash_input.rs) at the Shift press for the current solo Frame. A later direction press in that interval can supply a missing axis. A release cannot erase the launch. Only air dashes use the stored vertical keys, keeping ground shield holds live. The client ignores [key repeats](https://docs.rs/winit/latest/winit/event/struct.KeyEvent.html#structfield.repeat) and synthetic presses. The next step consumes the input. Losing focus or leaving play discards it. A burst keeps its original heading and sustained thrust uses live keys.

**The Mill flank in v0.1.33.** The [solo director](../crates/engine/src/sim/tactics.rs) checks for a stalled attack at its normal 720-tick interval. A stall requires an enemy-held Mill, no living rifleman assigned to the attack inside B and three different defenders reported firing at the assault outside B in the last three seconds. Two successive stalls allow a detour. Losing the armed lead pair reduces this to one. The [route check](../crates/engine/src/sim/infantry/flank.rs) traces six samples per approach against standing terrain and recent muzzle positions. The cheaper wing must beat the central approach. Only one row of at least three replacements or riflemen still on the spawn side can turn.

The existing movement step handles terrain, traffic and fire. Four arrivals, all remaining members or a four-second wait release the staged group. A blocked approach expires after 24 seconds. With at least three at the wall, a rifleman above 60% health can step around the corner. The first shot, lost health or a two-second timeout sends him back facing the fight. Others wait for his return or a three-second timeout. Each returning rifleman rests three seconds before another attempt. Death, scatter, a new assignment, securing B or switching to mission or network control clears the plan.

The [covering Frame](../crates/engine/src/sim/tactics/counterfire.rs) can protect an adjacent row during a live flank if the victim is within 16 metres and the shot came from its assigned point. The same-objective range stays at 30 metres. Both checks still require a recent report, range to the shooter and a clear shot from the weapon.

**Reinforcing the Mill in v0.1.34.** The [flank planner](../crates/engine/src/sim/infantry/flank.rs) keeps the initial route check. At a later 720-tick decision, three living flankers beyond the rally and within 30 metres of the Mill along the east-west axis can call up the other assault row. This requires an enemy-owned B and no uncommitted assaulter already inside. The second group uses the same side of the building with its own rally, crossing lane and posts at the far corner.

Each corner can send one rifleman as before. With four at their posts, two ready and at least three supporting from inside B at the other corner, a pair can move together. The two slots have separate sightlines. If the inner rifleman at the far corner reaches cover without a shot and is still unharmed after 72 ticks, he checks a wider angle. A hit, a shot or the original 120-tick timeout still ends the attempt. Each pair waits for both to return or time out.

**The [ridge patrol](../crates/engine/src/sim/infantry/patrol.rs)** keeps its existing A or C objective. While the Mill flank is active and B is enemy-held, three different muzzle reports from inside B in three seconds against that patrol can justify the long route. Its objective must be neutral or hostile, with no patrol member already inside and at least three reinforcements or soldiers still on the home side. They climb to separate positions, wait up to eight seconds for the others, traverse the ridge and defend the outside edge of their objective. Death, scatter, retasking or a change of game mode cancels the detour. A blocked approach expires after 42 seconds. Movement, capsule sweeps, shot checks, damage and capture weights use the existing simulation.

**Responding to fire at C in v0.1.35.** In solo Concord Valley, [the west guard](../crates/engine/src/sim/infantry/flank.rs) checks for a covered exit during the regular flank update. All five near and at least three far attackers must be inside Crown-held B on the north side. The three middle Militia soldiers must be at their posts with more than a third and at most 60% of their health. This leaves both ends of the line and at least three riflemen at the other corner.

[The patrol](../crates/engine/src/sim/infantry/patrol.rs) accepts help only when the Militia hold A and C, a patrol guard is inside C and a Crown rifle has fired at a C assignee inside its radius in the last three seconds. The trio climbs together and traverses the sheltered side of the hill. Its posts form a second line behind the patrol. A [routine reassessment](../crates/engine/src/sim/tactics.rs) that keeps B as the assault and C as the patrol preserves the assignment. The run expires after 30 seconds. The bridge has different terrain and no equivalent exit has been verified for the Crown.

**Anticipating rifle fire.** A failed [volley](../crates/engine/src/skirmish/fire.rs) can publish a world point for animation on the local Infantry snapshot. The first choice is the nearest opponent in the three metres beyond weapon range if a ray and a body check both pass. A nearby squadmate's recent shot can supply a last known position, or a flanker can raise toward the corner being checked. This field is absent from network traffic. Target selection and damage use the existing shot tests. The [Infantry renderer](../crates/game/src/combat_visuals/infantry.rs) raises over 0.133 seconds and uses movement for hip heading through the firing tick. The turn limit is 480 degrees per second unless a real shot requires a larger pivot to align the barrel. Only actual tracers start recoil.

**Covering the west road in v0.1.36.** During a Carrier reinforcement assignment, [the Mill guards](../crates/engine/src/sim/infantry/flank.rs) can respond to three distinct living Crown riflemen firing from B at allies more than 20 m west of its center. Their last shots must be within 72 ticks, one within a tick. A and C must still belong to the Militia. Every surviving flanker must have settled on the north wall of Crown-held B with at most 60% health and waited two seconds past readiness. With at least two west and three east, one rifleman per end above a third health can step out. A blocked attempt can retry at the next ordinary volley slot. A shot, damage or a two-second timeout sends the soldier back. See the [replay comparison](TACTICAL_MAP_DESIGN.md#covering-the-west-road-in-v0136).

### B. The `wgpu` render pipeline in `v0.1.15`

**[Mockup 07](mockups/07_third_person_7m_mech_gameplay.jpg) sets the target for gritty semi-realism.** At shoulder height, a seven-meter Tactical Frame should fill the foreground while Infantry, doorways and the clock tower establish scale down the street. Wet cobbles catch broken reflections, cold mist softens distant roofs and warm light picks out worn armor. Preserve the faction silhouettes from [18](mockups/18_continental_militia_4_variants.jpg), [19](mockups/19_orbital_crown_futuristic_4_variants.jpg) and [20](mockups/20_direct_lineage_minuteman_vs_vanguard.jpg). The cel shading and ink outlines explored in Mockup 06 are retired.

The [game renderer](../crates/game/src/renderer.rs) draws into a linear `Rgba16Float` scene target. The headless engine supplies poses, camera and gameplay state.

**Field uniforms and rubble in v0.1.37.** The [object buffer](../crates/game/src/renderer.rs) now puts the gait selector before the matrices. Its longest layout has 56 matrices and occupies 3,680 bytes. The [shared vertex code](../assets/shaders/pose.wgsl) reads 28 point transforms plus their inverse transposes for close-up uniforms. The 64-byte vertex format keeps the original four weights in the white tint channel and packs the four validated joint indices into 20 bits, exactly representable as a float. Other poses write only the prefix they need. Both faction meshes load with the scene, and the rifle uses its own rigid transform.

After the 300th physics step of each [collapse](../crates/game/src/fracture/collapse.rs), the [renderer](../crates/game/src/renderer/rubble.rs) stores the opaque geometry once per broken structure. The vertex and index buffers belong to its sector cover range. Each view draws it where it appeared in the dynamic index sequence. Water, smoke and impact effects still advance. A rewind or sector change releases the old cache. See [the replay checks](PERFORMANCE_ART.md#close-up-infantry-and-rubble-in-v0137).

**Reusable meshes in v0.1.36.** The [rigid mesh cache](../crates/game/src/renderer/rigid.rs) identifies a model by its ordered list of permanent parts and their unit scale. Each vertex stores a single joint index in the channel that carries leg weights on a Frame. Each active soldier or backpack uses a separate 1,056-byte object uniform with room for 15 matrices. The fan rotates independently of the housing. The main view, scope, shadows, mirror and three radiance projections use the same pose. Inactive slots retain capacity and draw nothing. Close-up cloth, crew and first-person equipment stay on the CPU.

1. **Directional shadows.** Outdoor Sectors support zero, one or two camera-centered cascades. The near map is 1536² with a 32 m projection radius. The far map is 1024² with a 135 m radius. The Barn Hangar uses at most one fixed 14 m projection. [Texel alignment](../crates/game/src/renderer/lighting.rs) keeps the shadows stable as the camera moves. The shadow quality in `lighting.y` selects Off, Near, Far or Ultra. Far uses a four-sample blocker search. Ultra reuses the two maps and filters a 3 × 3 neighborhood with quadratic weights and a depth correction for sloped receivers. Both searches drive nine comparison taps and fade out between 16 and 22 metres. The forward mirror uses distance to the physical camera for cascade selection and shadow softness. Each leaf uses the same wind and cutout coordinates in the main and shadow passes.
2. **Local light transport.** Either Ultra reflections or global illumination activates a [camera-local 3D field](../crates/game/src/renderer/radiance.rs). After shadow rendering, three orthographic projections inject light from current world geometry into the same grid. Each cell tracks the outgoing light and opacity of six faces independently. A compute pass adds a short-range estimate of a second diffuse bounce. Four reductions composite each face in depth order before averaging across the projected area. Global illumination gathers diffuse bounce, sky occlusion and a low-frequency mist contribution. Ultra reflections sample narrower cones on metal, glass and wet materials. See [Desktop Ultra](PERFORMANCE_ART.md#desktop-ultra) for bounds and trade-offs.
3. **Wet reflections.** On High an optional [outdoor pass](../crates/game/src/renderer/reflection.rs) mirrors the Sector and Frames across the local water plane or courtyard paving at about half the window width and height, rounded up to multiples of eight and capped at 1280 × 720. Ultra uses the forward material shader, reflected sky, tracers and particles, at window resolution up to 2560 × 1440. Its extra clip-space X flip preserves front faces. Three center-weighted reductions filter radiance and coverage together. A clamped sampler keeps highlights within the mirror. Ultra widens the filter with the projected footprint of the surface and retains more stone relief under thin water. At the Fort, the main pass fades the mirror weight in `sun_dir_reflect.w` to zero before the mirror changes from terrace to ocean height. The river and ocean use moving crests above a fixed resting waterline.
4. **Sky and surfaces.** [The sky shader](../assets/shaders/sky_crown.wgsl) moves an overcast panorama behind the Crown Ring. [The forward shader](../assets/shaders/surface.wgsl) uses nine spherical harmonic coefficients for diffuse sky light, GGX highlights and distance haze. The CPU tags each wall lantern with its cover and removes its contribution after a breach. The forward pass receives the ends of both animated sole capsules for each of up to eight visible Frames. Inside the Barn Hangar, pendant lamps and a flickering furnace warm the steel beneath cool skylight.
5. **Motion and atmosphere.** Foliage bends in the wind. [Atmospheric effects](../crates/game/src/atmosphere.rs) include rain streaks, mist, drifting leaves and chimney smoke outdoors, with dust and embers in the Barn Hangar. [Water impacts](../crates/game/src/water_impacts.rs) track the fitted soles, falling timber and detached limbs. Up to twelve contacts perturb the wet surface independently of ambient occlusion and particle quality. The renderer blends particles back to front with depth testing enabled and depth writes disabled. The [cockpit overlay](../assets/shaders/cockpit_crack.wgsl) draws after the particles when the Pilot switches to first person.
6. **Post-processing and HUD.** [Post-processing](../assets/shaders/post.wgsl) combines filmic tone mapping with optional half-resolution horizon-based ambient occlusion, bloom, edge anti-aliasing and color grading. The renderer draws `egui` last to keep HUD text sharp.

**Outdoor materials.** [Texture loading](../crates/game/src/renderer/lighting.rs) packs roughness in the linear alpha channel of each sRGB color tile. For the five photographed building and paving surfaces, the second array stores tangent normal XY, ambient occlusion and displacement. The shader reconstructs normal Z. `lighting.w` gates short parallax searches within 14 m, ray intersections behind six-over-six sashes within 28 m and [EON diffuse](https://jcgt.org/published/0014/01/06/paper.pdf) on porous outdoor surfaces. These calculations leave vertex positions and the depth buffer unchanged. A 4- or 7-step search interpolates the first crossing. Fracture pieces keep their own UVs. Particle IDs 47 and 48 select the rotating lighthouse beam and wind-driven rain.

**Frame finishes.** In the surface pass, IDs 30–37 use the eight Chassis atlases. Before mesh partitioning the loader measures [signed curvature](../crates/game/src/chassis/wear.rs) across shared positions. The color channels on these meshes carry local lens coordinates, an optic selector and the bend mask. IDs 38 and 39 refer to Gen-II and Gen-IV enamel on moving fittings. The ninth layer of the linear normal array is a [generated tile](../crates/game/src/renderer/finish.rs) with slopes in RG, scrape depth in B and paint breakup in A. The relief and gloss use local UVs with explicit gradients. The graphics switch travels in `lighting.z`. Lighting for the Barn Hangar approximates reflected windows and pendant lamps analytically. The clear coat follows the layered material approach in [Filament](https://google.github.io/filament/main/filament.html#materialsystem/clearcoatmodel). The particle shader handles booster plumes separately with material 43.

**Material authoring.** Each of the eight lineup models supplies its own atlas layer. The 28-joint decoder in `rig.rs` also loads both human uniforms. `chassis.rs` partitions Frame meshes into rigid socket parts at startup. The character renderer closes the hands around equipment attached at the wrist. These transforms affect appearance only. The headless engine retains the authoritative combat ray and collision dimensions. Standing surfaces use world-space projection. Moving fragments keep the projected texture coordinates they had at rest, including the inner faces of individual masonry pieces. The first part of each glTF material name selects its treatment. For example, `brick_`, `cobble_` and `timber_` select tiled surfaces, while `leaves_` and `blades_` enable wind motion. Keep the names in sync with `surface_kind` in `renderer/lighting.rs`. The [texture credits](../assets/textures/SOURCES.txt) list the eight diffuse and normal map pairs and the overcast sky.

**Lighting in motion.** The nearest muzzle flash and thruster pair cast short-lived light on nearby surfaces. The weapon follows the posed wrist while its tracer ends at the simulation's hit point. The reflection, shadow and tactical cameras share the same geometry for Infantry, weapons and armor. They skip the first-person hands and weapon.

**Outdoor atmosphere in v0.1.19.** [Mist](../crates/game/src/renderer/mist.rs) integrates [air and light](../assets/shaders/mist.wgsl) after both shadow passes. The main camera uses a 128 × 72 × 48 RGBA16F grid. Each column stores accumulated light and remaining transmission at distances from 0 to 132 m, spaced quadratically. Surfaces, smoke and sky sample the same frame at their visible depth. Only the main view uses the grid. The planar pass starts its own haze at the waterline. A separate block in the camera uniforms carries ten fire emitters and the lighthouse, leaving every combat light slot available.

**Wind.** The [vegetation upload](../crates/game/src/renderer/wind.rs) measures blade heights across material boundaries and marks bark sharing a node with a canopy. The [vertex deformation](../assets/shaders/wind.wgsl) runs in the main view, mirrors, shadows and light injection. Smoke, ash and leaves use the same prevailing wind as the rain. These changes stay in the game crate and leave simulation, collision and network state untouched.

**Ranged impacts.** The engine records the aim origin, original tracer muzzle, endpoint and optional [shot contact](../crates/engine/src/combat.rs) before damage can remove a struck solid. The firing ray supplies the same collider to damage resolution and material lookup. Each scene collider carries its one-based index in Rapier user data. Zero is reserved for objects outside the authored scene. The game maps the zero-based event index back to the matching mesh material and draws the [surface response](../crates/game/src/combat_visuals/ballistics.rs). The local event has no network or graphics dependency. [Weapon motion](../crates/game/src/combat_visuals/recoil.rs) samples fractional time between ticks without feeding the pose back into the shot.

**Rendering references.** [Microsoft's cascaded shadow guide](https://learn.microsoft.com/en-us/windows/win32/dxtecharts/cascaded-shadow-maps) explains the texel alignment used to keep moving shadows stable. The bloom pass draws on [LearnOpenGL's multiresolution approach](https://learnopengl.com/Guest-Articles/2022/Phys.-Based-Bloom). After reviewing [AMD's contrast adaptive sharpening](https://gpuopen.com/fidelityfx-cas/), we used the edge filter's existing samples to restore a little texture detail in low-contrast midtones. This custom filter adds no SDK dependency.

**Visual checks.** Start with High in Graphics to see both shadow cascades and wet reflections. Use the [camera capture instructions](../README.md#capture-a-camera-check) to compare the same street on foot, in chase view and from the cockpit. Check that the reticle stays readable through rain and smoke, armor keeps its surface detail in shadow and the Frame's feet meet the road during a stride.

---

### C. Rigid `.glb` Mech Rig, Analytic Two-Bone IK & Limb Loss *(Mockups 05, 07, 08, 11, 14)*

The local preview draws Frame parts from glTF models. When a Frame strides, the surface and shadow shaders apply the same thigh, shin and foot transforms. The same donor-specific geometry feeds the mirror pass. The two faction lineages share arm mounting conventions while preserving each donor's armor.

The [game loop](../crates/game/src/main.rs) interpolates a Frame and its arm poses only across snapshots with the same ID and Chassis kind and a displacement of at most four metres. Checking before interpolation prevents a relocation from appearing as several strides at high refresh rates. [Motion](../crates/game/src/motion.rs) applies the same distance check to its rendered pose history. The Pilot’s [first-person motion](../crates/game/src/combat_visuals/viewmodel.rs) reads velocity in the camera’s horizontal axes and offsets the weapon and hands. Neither the camera nor the simulation receives those offsets.

**Navigation and structural failure.** The engine resolves breakable solids with Rapier contacts and ray hits, drops dependent members and attached grapple points, scatters Infantry and rebuilds affected routes in solo play. The game crate uses the same workspace Rapier dependency for a separate cosmetic world. Standing surfaces disappear together in shadow, reflection and main passes. The renderer prepares clipped sections with closed backs and edge surfaces, then animates them in the shared debris simulation. Large impacts can replace a section with smaller Rapier bodies inheriting its motion. Parent colliders retire after all contacts for that tick have been read. Loose bricks and boards remain in the pile. Smaller chips, dust and spray scale with the particle setting. See [destruction research](DESTRUCTION.md) and [animation and rendering](PERFORMANCE_ART.md) for scope, tests and limitations.

- **Rigid armor hierarchy.** Parent individual plates to bones in Blender with `Object > Parent > Bone Relative`. Preserve the hierarchy on glTF export for socket-based attachment and detachment.
- **Closed-Form Two-Bone IK (~30 lines of `glam`):** Use exact law-of-cosines triangle solving for mech arms (aiming the Rail-Musket straight at the 3rd-person reticle convergence point) and legs (planting feet on uneven Appalachian slopes & stone ramparts).
- **Modular Limb-Loss & Barn Hangar (`MechLimbSpec` in `.ron`):**
  - Each socket (`Head`, `LeftArm`, `RightArm`, `LeftPauldron`, `Core`) is a separate child entity holding `LimbHealth { current, max }`, `PartMeshHandle`, and `OriginFaction`.
  - When HP hits `0`, detach the entity from the mech parent, hand it a **`rapier3d` dynamic `RigidBody`**, impulse it outward with spinning torque, and spawn socket spark/smoke emitters.
  - The **Barn Hangar (*Mockup 05*)** edits the exact same `Loadout` struct (saved as `.ron` text), letting you bolt a salvaged white-and-gold *Royal Dragoon* right arm onto a navy *Minuteman* torso seamlessly.
  - **Mockup 14 (*"Last Shooting"* Finale):** Simply detach `Head` and `LeftArm` sockets, overload the chest Lantern Core emissive uniform, and lock the surviving `RightArm` IK target `+90°` straight skyward!

---

### D. Agile Pilot FPS Movement (`rapier3d 0.36.1`) *(Mockups 01, 12)*

- Use `rapier3d::control::KinematicCharacterController` (`autostep`, `snap_to_ground`, `max_slope_climb_angle`, `min_slope_slide_angle`) querying an ephemeral `QueryPipeline` created each tick via **`broad_phase.as_query_pipeline(...)`**.
- **Wall-Running:** Cast left/right capsule/ray probes perpendicular to view forward; when airborne above minimum speed near a wall with normal `n`, project velocity onto the wall plane (`v - v.dot(n) * n`), reduce gravity by 75%, apply slight camera roll (`±10°`), and push away with `n * jump_kick + UP * boost` on jump.
- **Grapple & Mantle:** Forward raycast latches onto chimneys, balcony rails, barn eaves, or mech chest hatches with a spring-damper reel acceleration; dual chest/head shape casts detect vaultable stone walls (`1.2m` cover) and balcony ledges (`3.5m` height).

---

### E. Dual `[V]` Camera & Throttled Tactical PiP *(Mockups 02, 07, 09, 10)*

- **Third-person chase.** Collision probes clamp the shoulder offset and boom length so the camera can follow a Frame past walls and through narrow streets.
- **First-person cockpit.** The camera moves to the Frame's eye point. A screen-space canopy and damage-driven glass cracks render in the main scene pass.
- **Overhead tactical map.** While the skirmish map is open, the renderer updates a 480×270 offscreen preview at most ten times per second for display in `egui`.

---

### F. Knox's Portable "Lantern" AI Core & Dual-Scale `rerecast` NavMeshes *(Mockups 12, 13, 14)*

- **Persistent Soul vs. Expendable Body:** Store `KnoxCore { memory_flags, bond_level, chassis_history, bark_cooldowns, current_state }` as a global/singleton resource detached from any specific mech entity.
  - States: `DockedActive(Entity)` → `EjectedCarried` (glowing brass lantern held in pilot viewmodel with mini point light!) → `Inserting(Entity, f32)` → `BootingChassis(Entity)` (Knox even reacts in voice lines when slotted into an enemy *Royal Dragoon* frame!).
- **Dual-Scale Pure-Rust NavMeshes (`rerecast 0.5` + `polyanya 0.18.0`):**
  - Bake **two completely separate** `PolygonNavmesh` assets from level geometry (so differing clearances never merge and break routing):
    1. **`NavMap A` (Pilot `1.8m`):** `radius = 0.4m`, `height = 1.8m`, `max_climb = 0.4m`, `max_slope = 45°` (stairs, interiors, 2nd-story foundry balconies).
    2. **`NavMap B` (Mech `7.0m`):** `radius = 1.8m`, `height = 7.0m`, `max_climb = 0.8m`, `max_slope = 35°` (courtyards, streets, covered bridges).
  - Query optimal any-angle routes directly via `polyanya::Mesh::path(...)` converted through `RecastFullMesh`.
- **Native Rust AI Brain (Zero External AI Crate):** In Rust, **enums + exhaustive `match`** beat heavyweight node-graph plugins. Model Knox's `[Q]` tactical orders (`Follow`, `Guard`, `Suppress`, `Hold`, `Embark`, `LastStand`) as a clean Hierarchical State Machine module (~400 lines) with utility target scoring, cover selection rays, and event-driven combat bark triggers.
- **Knox Radio Voice (`kira 0.12.6`):** Route voice clips through a dedicated `kira` mixer track applying a band-pass filter and subtle damage-scaled distortion so Knox sounds authentically like a rugged brass-lantern radio unit.

---

### G. Blender 5.2 as Visual Level Editor & Terrain Pipeline

- Export colonial town blocks, foundry courtyards, barns, and *Concord Valley* slices from **Blender 5.2** as `.glb` files using **glTF custom properties (`extras`)** on Blender Empties and meshes:
  - `{"collider": "trimesh"}` / `{"collider": "convex"}` / `{"collider": "cuboid"}` / `{"collider": "none"}`
  - `{"grapple_anchor": "rooftop" | "balcony" | "ledge" | "chimney" | "frame_hatch"}`
  - `{"target_dummy": "armored", "max_health": 100.0}`
  - `{"weapon_pickup": "m76_minuteman_rifle" | "crown_coil_carbine" | "pilot_rail_musket"}`
  - `{"frame_weapon_pickup": "frame_rail_musket" | "crown_heavy_autocannon"}`
  - `{"frame_spawn": "minuteman" | "royal_dragoon"}`
  - `{"spawner": "royal_dragoon", "team": "crown"}`
  - `{"capture_zone": "B_FOUNDRY", "radius": 18.0}`
  - `{"knox_socket": "chest_core"}` / `{"limb_socket": "left_arm"}`
- **Reloading assets.** The [watcher](../crates/game/src/watcher.rs) tracks `surface.wgsl`, `sky_crown.wgsl`, `cockpit_crack.wgsl`, tuning files and the Colonial Courtyard scene. `F5` requests all watched assets, including the Courtyard. Rebuild the game after editing `post.wgsl`, `reflection.wgsl`, `inject.wgsl` or `radiance.wgsl`, which are embedded at compile time. Reloading `surface.wgsl` also rebuilds the injection pipeline with the new shared functions.
- **Terrain and forests.** The [Blender scripts](../scripts/) build the current [Sector scenes](../assets/scenes/) with authored terrain, architecture and autumn vegetation. Keep decorative geometry separate from collision and navigation tags. A chunked heightfield and GPU-instanced trees remain options for larger valley maps.

---

### H. Co-Op Networking & Possession Hotswapping

- **Milestone 5 Architecture:** Host-authoritative **2–4 player online co-op + 24v24 AI bots** using **`renet 2.0.1` + `renet_steam 4.0.0` (`steamworks 0.13.1`)** over Valve's P2P relay (**zero port forwarding, zero paid dedicated servers**). *(Can develop locally on LAN first via `renet_netcode 2.0.1` loopback before hooking in Steam AppID `480` Spacewar for dev testing!)*
- **Possession Model:** Maintain a clean `HashMap<PlayerId, ControlledEntity>` table on the host. Whether a player climbs into Knox, ejects onto foot, or uses the *Concord Valley* tactical map to snap to a squadmate/frame (*Mockup 09*), it's just **one authoritative `PlayerControlSwap` packet** reassigning input routing + camera attachment.
- **Bandwidth Budget:** Unreliable `20–30 Hz` compact entity snapshot deltas (`quantized pos/yaw/pitch + anim state`), reliable channel for discrete events (`LimbDetached`, `CoreTransferred`, `SectorCaptured`, `KnoxBark`).

---

## 5. Calls We Made (Sensible Defaults) & What's Left to the Builder

### Calls We Made (Override Anytime)
- **Fixed `60 Hz` deterministic simulation tick** with interpolated rendering.
- **Pinned single-version crate graph** (`wgpu 30.0.2`, `winit 0.30.13`, `glam 0.33`, `rerecast 0.5` + `polyanya 0.18.0`, `rapier3d 0.36.1`) + disk-safe `[profile.dev]` to stay under `~3 GB` in `target/`.
- **Blender 5.2 + `.glb` `extras` + `F5` live hot-reload** instead of building a custom GUI level editor.
- **Rigid `Bone Relative` `.glb` hierarchy + closed-form Two-Bone IK** before tackling soft-skinned organic human character animation (boxy/low-poly articulated pilot silhouettes first).
- **Mockup 07 lighting and materials.** Use textured armor, directional shadows, wet surfaces and overcast daylight to establish scale and depth.
- **2–4P co-op + 24v24 bots** over `renet_steam` (with `renet_netcode` loopback for local dev) before any 64P PvP ambition.
- **`.ron` text files** for all weapons, limb parts, hangar loadouts, and Knox dialogue lines.

#### Builder Check Resolutions (Added After Fresh Engineer Review)
- **Windows x64 native primary target** (code stays Linux/Steam Deck-clean via `wgpu`/`winit`; Web/WASM is **not** targeted for v1 because `steamworks` and multi-threaded `rapier3d`/`rerecast` are native-first).
- **Co-op netcode fidelity:** **Client-side prediction + light reconciliation** for the player's own pilot/mech only; **`20 Hz` interpolated snapshots** for remote players and bots; **cosmetic per-client detached debris** triggered by reliable `LimbDetached { seed, impulse }` events; **session ends cleanly if host leaves** (no host migration in v1).
- **Bot tiering & ballistics:** Out of 48 combatants, **~4–8 full-fidelity 7m mechs** (per-limb rigid colliders synced to IK pose + limb detachment) + **~40 lightweight infantry** (single capsule collider, throttled AI tick). **Hitscan rays + visible tracer ribbons** for kinetic rifles/rail-muskets; physical projectiles only for slow arcing ordnance.
- **Destructible mech limbs & gameplay penalties:** `Head` (degrades reticle/comms static), `LeftArm` (drops shield/off-hand), `RightArm` (drops primary weapon, forcing sidearm/eject), `LeftPauldron`/`RightPauldron` (armor buffer), `Core` (critical reactor eject warning).
- **Offline navmesh baking (`cargo run --bin bake_nav`) & static geometry:** Binary `.nav` files baked offline and loaded instantaneously at runtime (`1.8m` pilot navmesh covers **combat town/interior islands**, not open `1 km²` woods; `7.0m` mech navmesh covers streets/courtyards). Level geometry is **static in v1** (no runtime navmesh carving).
- **Animation strategy.** Use rigid Frame parts and procedural motion. The current stride blends leg transforms in the vertex shader.
- **Lighting budget.** One directional light supports up to two shadow cascades outdoors. Barn Hangar lamps and furnace light use local unshadowed contributions.
- **Frame movement and boarding.** Solo Frames can sustain ground boost, hop and dash in midair. The Spectre can fly. Boarding, ejection and Core transfer blend cameras over roughly 0.4 seconds. Ejection launches the Pilot upward.
- **Shader reload.** Validate each watched WGSL pipeline before replacing the previous working version. See Section 4G for the files covered by `F5`.

### Left to the Builder
- Binary wire codec for `renet` packets (e.g., `postcard` or `bincode` over `serde`).
- Tune shadow range, wet reflections, particle density and grading against Mockup 07 while measuring frame time on the target GPU.
- Exact keybind remapping persistence format and audio clip asset sourcing/recording pipeline.
- Whether to stay on `rerecast 0.5 + polyanya 0.18.0` long-term or upgrade to `rerecast 1.0.0` once `polyanya` bumps its `rerecast` constraint (or write a ~120-line A\*/funnel query directly over `PolygonNavmesh`).

### Open Creative Decisions for You & Your Friend *(Before Starting Milestone 5 / Full Loop)*
1. **Co-op Knox & Unit-Switching Rules:** Does each co-op player get **their own personal Lantern AI partner**, or does the whole squad share **one Knox**? Can *Battlefield*-style switching jump into **any allied AI bot**, or only your own pilot/mech pair?
2. **Salvage Acquisition:** Should enemy arms/parts be **auto-unlocked after kills/sorties** or **physically picked up on the battlefield** (and is loadout/Knox progression per-player or shared on the host)?
3. **Demo vs. Match Loop:** Should Milestones 1–6 start as **quick standalone test scenes** (one sandbox per feature) or wire straight into a **continuous *Battlefield* ticket-bleed match loop** carrying Knox's bond directly into the *Last Shooting* finale?

---

## 6. Cargo Workspace Layout, Collaboration & 6-Milestone Roadmap

```text
orbital-rebellion/
├── docs/                       # Concept mockups + TECHNICAL_BLUEPRINT.md
├── assets/
│   ├── models/                  # Frame meshes and armor atlases
│   ├── scenes/                  # Sector GLBs
│   ├── shaders/                 # surface, sky_crown, reflection, inject, radiance, cockpit_crack, post
│   ├── textures/                # Surface maps, HDR sky and credits
│   └── tuning/                  # Gameplay and dialogue tables
├── scripts/                     # Blender scene builders
└── crates/
    ├── engine/src/              # Headless simulation, physics, AI, navigation and scene data
    └── game/src/
        ├── main.rs              # winit loop, fixed ticks and rendering
        ├── renderer.rs          # wgpu pipelines and frame submission
        ├── renderer/            # Lighting, reflections, post-processing and capture
        ├── graphics.rs          # Graphics preferences
        ├── frame_visuals.rs     # Frame poses and equipment
        ├── combat_visuals.rs    # Infantry, weapons and combat effects
        ├── atmosphere.rs        # Weather, smoke, dust and embers
        └── watcher.rs           # Live asset reload
```

### 6-Milestone Vertical Slice Roadmap

| Milestone | Playable Goal | Friend A (Engine / Net / AI) | Friend B (World / Art / Design) |
| :--- | :--- | :--- | :--- |
| **1. First Triangle to Greybox Courtyard** | Render the Colonial Courtyard and Crown Ring in `wgpu`. Sprint, wall-run, grapple, board a seven-meter Frame and transfer the Lantern Core to another Chassis. | `crates/game` for `winit`, `wgpu` and asset reload. `crates/engine` for movement and core transfer. | Blender 5.2 courtyard `.glb` (`2m/3.5m/7m` grid + `extras` tags) + `.ron` weapon/mech specs. |
| **2. Knox Comes Alive** | Knox autonomously fights a target enemy in the courtyard while you flank on the 2nd-story balcony (*Mockup 12*) with `[Q]` orders & radio barks. | Dual `rerecast 0.5`/`polyanya` navmaps (`1.8m` & `7.0m`) + `knox.rs` Rust HSM + `kira` radio filter. | Combat bark `.ron` table + 15 recorded placeholder voice clips. |
| **3. Original 7m Heroes** | Real Bandai-safe *Minuteman Mk.III* and *Royal Dragoon* frames with rigid limbs, analytic Two-Bone IK, detachable debris, and `[V]` 1P/3P camera (*Mockups 11, 13*). | `gltf` rigid hierarchy + 2-bone `glam` IK + `rapier3d` detached limb debris + `SpringArm` 3P cam. | Mockup 11 → Tripo/Meshy `.glb` → Blender 5.2 `Bone Relative` cleanup & palette masks. |
| **4. Attrition & Barn Hangar** | Cracked-glass WGSL cockpit sparks as hull drops (*Mockup 02*); salvage enemy arms inside the `egui` Barn Hangar (*Mockup 05*). | `cockpit_crack.wgsl` overlay, eject launch, `egui` Hangar loadout serializer. | Barn Hangar `.glb` interior + walnut `M76` & Rail-Musket models. |
| **5. Co-Op & Concord Valley** | 2-player online co-op fighting alongside 24v24 AI bots across autumn Appalachian hills with a throttled `480×270` PiP tactical map (*Mockup 09*). | `renet_netcode` -> `renet_steam` P2P co-op, `PlayerControlSwap` RPCs, offscreen PiP pass. | `1024×1024` heightmap + brick mill/bridge/crashed carrier `.glb`s + autumn tree meshes. |
| **6. "Last Shooting" Vertical Slice** | Scripted campaign-finale demo matching Mockup 14: headless, left-armless vertical golden-blue Rail-Musket pillar into the Orbital flagship! | Socket detach finale sequence, skyward IK lock, instanced ribbon beam & audio swell. | Star-fort rampart `.glb`, flagship dreadnought mesh, finale music stems. |

---

## 7. Verified Primary-Source References

1. **Cargo Profiles (`debug = "line-tables-only"`, `[profile.dev.package."*"]`, `strip`):** https://doc.rust-lang.org/cargo/reference/profiles.html
2. **Windowing & GPU Rendering Triad (`egui` / `egui-wgpu` / `egui-winit` `0.38.1`, `wgpu 30.0.2`, `winit 0.30.13`):**
   - https://crates.io/crates/egui · https://crates.io/crates/egui-wgpu · https://crates.io/crates/egui-winit
   - https://crates.io/crates/wgpu · https://crates.io/crates/winit
3. **Math, ECS, Assets, Audio & Serialization:**
   - `glam` (`0.33` pin): https://crates.io/crates/glam
   - `hecs` (`0.11.2`): https://crates.io/crates/hecs
   - `gltf` (`1.4.1`): https://crates.io/crates/gltf
   - `kira` (`0.12.6`): https://crates.io/crates/kira
   - `bytemuck` (`1.25.2`), `image` (`0.25.10`), `pollster` (`1.0.3`), `ron` (`0.12.3`), `serde` (`1.0.230`): https://crates.io/crates/bytemuck · https://crates.io/crates/image · https://crates.io/crates/pollster · https://crates.io/crates/ron · https://crates.io/crates/serde
4. **3D Physics (`rapier3d 0.36.1` — `glamx` + `BroadPhaseBvh::as_query_pipeline` + `KinematicCharacterController`):** https://crates.io/crates/rapier3d · https://docs.rs/rapier3d/0.36.1/rapier3d/
5. **Pure-Rust NavMesh & Pathfinding (`rerecast 0.5` + `polyanya 0.18.0` `recast` feature):** https://crates.io/crates/rerecast · https://github.com/janhohenheim/rerecast · https://crates.io/crates/polyanya · https://docs.rs/polyanya/latest/polyanya/
6. **Standalone Co-Op Networking (`steamworks 0.13.1`, `renet 2.0.1`, `renet_netcode 2.0.1`, `renet_steam 4.0.0`, `quinn 0.11.12`):** https://crates.io/crates/steamworks · https://docs.rs/steamworks/latest/steamworks/networking_sockets/index.html · https://crates.io/crates/renet · https://crates.io/crates/renet_netcode · https://crates.io/crates/renet_steam · https://crates.io/crates/quinn
7. **Blender 5.2 LTS & Rigid Bone Parenting (`Bone Relative`):** https://www.blender.org/download/releases/5-2/ · https://docs.blender.org/manual/en/latest/animation/armatures/skinning/parenting.html
8. **Image-to-3D `.glb` Blockout APIs (Tripo 3D v3 & Meshy OpenAPI):** https://platform.tripo3d.ai/docs · https://docs.meshy.ai/
9. **Git LFS:** https://git-lfs.com/
