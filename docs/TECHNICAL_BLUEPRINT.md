# Orbital Rebellion — Custom Rust Engine Design & Technical Blueprint (Approach A)

*Revision 2 — December 22, 2026. Switched from Godot 4.8 to **Approach A: bespoke, zero-framework pure-Rust custom engine** (`rustc 1.96.0`) per project direction. Every crate version, dependency constraint, and API signature below was verified against primary Rust sources (`crates.io`, `docs.rs`, `doc.rust-lang.org`, `blender.org`).*

---

## 1. Intent, Goals, Non-Goals & Anti-Goals

### Intent & Why
Bring all **14 *Orbital Rebellion* mockups** to life—agile *Titanfall*-style FPS gunplay, **7m original Bandai-safe tactical mechs** (*Minuteman Mk.III* vs. *Royal Dragoon*), **Knox's portable brass "Lantern" AI Core**, *Battlefield*-style combined-arms switching, an **Appalachian hollow vs. gilded Orbital Crown** world, and the headless one-armed **"Last Shooting" sacrifice finale**—on top of a **lean, zero-bloat custom Rust engine** that you and your friend own 100%.

### Goals
- **Rock-solid performance:** Target **60–120 FPS at 1080p** on the audited development PC (`AMD Radeon 780M` integrated GPU, `15.3 GB` shared RAM).
- **Tight disk footprint:** Keep `target/` **under ~2.5–3 GB** inside the PC's `30.0 GB` free disk space via disk-safe Cargo profiles.
- **Zero third-party engine bloat or churn:** Small, pinned, mutually compatible crate graph (~12–15 direct dependencies), zero hidden GUI scene black boxes, zero royalties, zero breaking framework rewrites every quarter.
- **Smooth 2-friend workflow:** Use **Blender 5.2 LTS** *(already installed)* as the visual level/asset editor via `.glb` exports + `extras` JSON tags + `F5` live hot-reload, so both friends can build worlds, weapons, and mechs comfortably.
- **Co-op combined arms:** **2–4 player online co-op + 24v24 AI bots** over zero-port-forwarding P2P networking (Steam relay) with instant possession switching between pilots and 7m frames.

### Non-Goals
- Building a standalone general-purpose GUI game/level editor (Blender 5.2 + in-game `egui` `F1` debug inspector cover our needs).
- 64-human-player dedicated-server MMO matchmaking or anti-cheat in v1.
- Photorealistic raytraced global illumination, Nanite-style micropolygon streaming, or organic facial lip-sync animation (we embrace the **stylized cel-shaded / "illustrated gritty" aesthetic** from Mockup 06 Left + Mockup 11).

### Anti-Goals (Would Count As Failure Even If It Compiles)
- Pulling in a 300-crate engine framework monolith that bloats `target/` past 10+ GB and recreates third-party engine lock-in.
- Mixing duplicate versions of `wgpu`, `winit`, or `glam` inside the dependency tree.
- Blocking level, story, or mech-art iteration behind raw hardcoded Rust vertex arrays instead of fast `.glb` + `.wgsl` hot-reloading.

---

## 2. Approaches Considered & Decision

| Approach | Summary | Tradeoffs | Decision |
| :--- | :--- | :--- | :--- |
| **Approach A — Zero-Framework Custom Rust Micro-Engine** | ~15 focused direct crates (`winit`, `wgpu`, `hecs`, `rapier3d`, `rerecast`+`polyanya`, `gltf`, `kira`, `egui`, `renet`+`steamworks`), own `main()` loop, own WGSL toon renderer. | **Highest performance & ownership**, tiny binary & `target/`, zero framework churn. Costs upfront renderer/IK/netcode plumbing (~2–4 months of core engine work). | **CHOSEN** |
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
| `image` | **`0.25.10`** | Texture decoding (`.png`/`.jpg`/heightmaps) | Loads albedo/ramp/heightmap textures into `wgpu::Texture`. |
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

## 4. Custom Engine Architecture & How All 14 Mockups Work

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
    Ren["wgpu 30 WGSL Renderer (Shadow / Toon / Outline / Sky / FX)"]
    UI["Diegetic Post Shader + egui 0.38 HUD & Hangar"]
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

### B. Purpose-Built `wgpu 30` WGSL Render Pipeline *(Mockups 01, 04, 06, 11, 14)*

Because we're targeting the crisp **cel-shaded / "illustrated gritty"** look (*Mockup 06 Left* paired with *Mockup 11*'s bold silhouettes), our entire renderer stays ~2,000 lines of clean Rust + WGSL with **6 focused passes**:

1. **Cascaded Directional Shadow Pass (2 cascades):** Near cascade (`0–35m`, sharp cockpit/courtyard shadows around Knox and brick balconies) + far cascade (`35–160m`, rolling Appalachian ridges).
2. **Stylized Toon-Lit Opaque Pass:** Single uber-shader using quantized 3-band diffuse shading (`step` / smooth-stepped `N·L` ramp), crisp metallic rim specular, tri-mask faction color tinting (`Minuteman` indigo/buckskin vs. `Royal Dragoon` porcelain/crimson/gold), and distance-tinted autumn atmospheric fog.
3. **Inverted-Hull Outline Pass:** Second draw of opaque hero/prop meshes with **front-face culling** and small view-distance-clamped vertex extrusion along smoothed normals in dark ink charcoal (`#12151e`), locking in the *Mockup 06 Left* graphic-novel mecha readability.
4. **Procedural Orbital Crown Sky Pass:** Fullscreen triangle WGSL shader rendering the twilight/overcast gradient, the giant **gilded Orbital Crown ring arching overhead** (*Mockups 01 & 04*), twinkling estate lights, and animated white-gold re-entry drop trails at near-zero VRAM/GPU cost.
5. **Additive FX, Thruster Trails & Vertical Beam Pass:** Instanced camera-facing billboard quads for sparks, smoke plumes, muzzle flashes, and *Mockup 14*'s colossal golden-blue Rail-Musket sky beam (`Trail3D`-style ribbon geometry updated from ring buffers).
6. **Diegetic Damage Post Pass + `egui` HUD Pass:** Fullscreen WGSL pass driving cockpit spiderweb cracks, static glitch scanlines, and amber impact vignette directly from `hull_damage_ratio: f32` (*Mockup 02*), followed by crisp `egui 0.38` overlays for the tactical compass, `KNOX` comms card, Barn Hangar loadout, and live overhead map (*Mockups 05, 09, 12*).

---

### C. Rigid `.glb` Mech Rig, Analytic Two-Bone IK & Limb Loss *(Mockups 05, 07, 08, 11, 14)*

- **Zero Vertex Skinning Required for Mechs:** Export *Minuteman Mk.III* and *Royal Dragoon* from **Blender 5.2** with rigid armor meshes parented via **`Object > Parent > Bone Relative`** to the skeleton. On `.glb` load via `gltf 1.4.1`, each bone/mesh node becomes a plain `hecs` entity with `LocalTransform` + `Parent` + `WorldTransform`—no GPU skinning palette needed for rigid steel plates, making rendering blazingly fast!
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

- **3rd-Person Chase Cam (`7m` scale readability):** Over-the-shoulder boom clamped by a `rapier3d` raycast against **environment collision groups only** (never snapping on allied infantry!). Aim raycast from camera center gives muzzle convergence so the Rail-Musket always fires where the crosshair sits.
- **1st-Person Panoramic Cockpit:** Switches directly to an internal cockpit camera offset rendering a lightweight low-poly cockpit frame (lever stenciled `LIBERTY OR EJECT`, analog switches, amber spark emitters) + damage-driven WGSL cracked-glass overlay in the **same render pass**—zero expensive multi-viewport overhead on the Radeon 780M.
- **Overhead Tactical Map PiP *(Mockup 09)*:** Render a secondary `480×270` offscreen `wgpu::Texture` **only while the map screen is open**, throttled to **10 Hz (`0.1s` timer)** and displayed inside `egui`—live visual feel at <3% frame budget.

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
  - `{"grapple_anchor": "rooftop" | "balcony" | "chimney" | "frame_hatch"}`
  - `{"target_dummy": "armored", "max_health": 100.0}`
  - `{"weapon_pickup": "m76_minuteman_rifle" | "crown_coil_carbine" | "pilot_rail_musket"}`
  - `{"frame_weapon_pickup": "frame_rail_musket" | "crown_heavy_autocannon"}`
  - `{"frame_spawn": "minuteman" | "royal_dragoon"}`
  - `{"spawner": "royal_dragoon", "team": "crown"}`
  - `{"capture_zone": "B_FOUNDRY", "radius": 18.0}`
  - `{"knox_socket": "chest_core"}` / `{"limb_socket": "left_arm"}`
- **`F5` Live Hot-Reload (Huge DX Multiplier):** Pressing `F5` (or optional file-mtime polling in dev builds) re-reads `.wgsl` shaders (with safe fallback on compile error so the game never crashes!), `.ron` weapon/mech specs, and `.glb` scene chunks immediately—giving you near-editor iteration speed with zero custom GUI editor code.
- **Appalachian Terrain & Autumn Forests:** Single heightmap PNG (`1024×1024` covering a `1 km × 1 km` valley slice) turned into a chunked vertex-grid mesh + matching `rapier3d` `ColliderBuilder::heightfield`, topped with **GPU-instanced** autumn pine and maple tree meshes drawn in ~3–5 draw calls total (no per-tree CPU draw overhead).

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
- **Stylized toon + inverted-hull outlines + procedural WGSL Orbital Crown sky** (*Mockup 06 Left* aesthetic).
- **2–4P co-op + 24v24 bots** over `renet_steam` (with `renet_netcode` loopback for local dev) before any 64P PvP ambition.
- **`.ron` text files** for all weapons, limb parts, hangar loadouts, and Knox dialogue lines.

#### Builder Check Resolutions (Added After Fresh Engineer Review)
- **Windows x64 native primary target** (code stays Linux/Steam Deck-clean via `wgpu`/`winit`; Web/WASM is **not** targeted for v1 because `steamworks` and multi-threaded `rapier3d`/`rerecast` are native-first).
- **Co-op netcode fidelity:** **Client-side prediction + light reconciliation** for the player's own pilot/mech only; **`20 Hz` interpolated snapshots** for remote players and bots; **cosmetic per-client detached debris** triggered by reliable `LimbDetached { seed, impulse }` events; **session ends cleanly if host leaves** (no host migration in v1).
- **Bot tiering & ballistics:** Out of 48 combatants, **~4–8 full-fidelity 7m mechs** (per-limb rigid colliders synced to IK pose + limb detachment) + **~40 lightweight infantry** (single capsule collider, throttled AI tick). **Hitscan rays + visible tracer ribbons** for kinetic rifles/rail-muskets; physical projectiles only for slow arcing ordnance.
- **Destructible mech limbs & gameplay penalties:** `Head` (degrades reticle/comms static), `LeftArm` (drops shield/off-hand), `RightArm` (drops primary weapon, forcing sidearm/eject), `LeftPauldron`/`RightPauldron` (armor buffer), `Core` (critical reactor eject warning).
- **Offline navmesh baking (`cargo run --bin bake_nav`) & static geometry:** Binary `.nav` files baked offline and loaded instantaneously at runtime (`1.8m` pilot navmesh covers **combat town/interior islands**, not open `1 km²` woods; `7.0m` mech navmesh covers streets/courtyards). Level geometry is **static in v1** (no runtime navmesh carving).
- **Animation strategy:** Rigid `.glb` transform hierarchies + procedural/code-driven IK & springs first (no GPU vertex skinning shaders until organic human silhouettes demand it).
- **Lighting budget:** **1 shadowed directional sun (2 cascades) + up to 8 nearest unshadowed local point lights + hemisphere ambient** in a single-pass forward toon shader (no forward+/clustered pass or baked lightmaps).
- **Mech locomotion & boarding:** Grounded agile walker with **short horizontal boost-dash & thruster hop** (no sustained flight); **brief ~0.4s context-key camera blend** for boarding/ejecting/core transfer plus upward ballistic eject launch.
- **`F5` hot-reload semantics:** `.wgsl` shaders and `.ron` data reload **in-place**; reloading a `.glb` level **resets the active scene** cleanly while restoring the player spawn/camera transform (no complex live ECS structural diff/rebind).

### Left to the Builder
- Binary wire codec for `renet` packets (e.g., `postcard` or `bincode` over `serde`).
- Exact cel-shade lighting band thresholds, outline thickness scaling curve, and autumn color grading LUT.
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
├── .gitattributes              # Git LFS for *.glb, *.blend, *.png, *.wav, *.ogg, *.exr
├── docs/                       # Concept mockups + TECHNICAL_BLUEPRINT.md
├── engine/                     # Lean reusable custom Rust engine crate (~12 modules)
│   ├── src/
│   │   ├── app.rs              # winit loop, fixed 60 Hz accumulator, F5 hot-reload
│   │   ├── gfx/                # wgpu 30 device, shadow/toon/outline/sky/FX/post passes
│   │   ├── ecs.rs              # hecs helpers, Transform hierarchy propagation
│   │   ├── physics.rs          # rapier3d 0.36 wrapper, KCC & BroadPhaseBvh queries
│   │   ├── nav.rs              # dual 1.8m / 7.0m rerecast + polyanya maps
│   │   ├── assets.rs           # gltf 1.4 loader, extras JSON tag parser, image loader
│   │   ├── audio.rs            # kira 0.12 mixer + Knox radio DSP bus
│   │   └── ui.rs               # egui 0.38 integration & F1 inspector
│   └── shaders/                # toon.wgsl, outline.wgsl, sky_crown.wgsl, cockpit_crack.wgsl
└── game/                       # Orbital Rebellion game binary crate
    ├── src/
    │   ├── pilot.rs            # wall-run, slide, grapple, M76 gunplay
    │   ├── mech.rs             # 7m sockets, limb attrition, 2-bone IK, [V] cameras
    │   ├── knox.rs             # portable Lantern Core resource, HSM AI & barks
    │   ├── director.rs         # Battlefield possession swap, capture zones, finale
    │   ├── net.rs              # renet_netcode loopback + renet_steam P2P co-op
    │   └── main.rs
    └── data/                   # .ron tuning tables (weapons, limbs, Knox lines) & .glb/.png
```

### 6-Milestone Vertical Slice Roadmap

| Milestone | Playable Goal | Friend A (Engine / Net / AI) | Friend B (World / Art / Design) |
| :--- | :--- | :--- | :--- |
| **1. First Triangle to Greybox Courtyard** | `wgpu` toon + Orbital Crown sky running at 120 FPS; sprint, wall-run & grapple in a Blender-exported colonial courtyard; hop into a 7m box-mech; pull out a glowing cylinder core and drop it into a second box-mech. | `engine/` (`winit` + `wgpu 30` + `hecs` + `rapier3d 0.36` + `F5` reload) + `pilot.rs` + core transfer. | Blender 5.2 courtyard `.glb` (`2m/3.5m/7m` grid + `extras` tags) + `.ron` weapon/mech specs. |
| **2. Knox Comes Alive** | Knox autonomously fights a target enemy in the courtyard while you flank on the 2nd-story balcony (*Mockup 12*) with `[Q]` orders & radio barks. | Dual `rerecast 0.5`/`polyanya` navmaps (`1.8m` & `7.0m`) + `knox.rs` Rust HSM + `kira` radio filter. | Combat bark `.ron` table + 15 recorded placeholder voice clips. |
| **3. Original 7m Heroes** | Real Bandai-safe *Minuteman Mk.III* and *Royal Dragoon* frames with rigid limbs, analytic Two-Bone IK, detachable debris, and `[V]` 1P/3P camera (*Mockups 11, 13*). | `gltf` rigid hierarchy + 2-bone `glam` IK + `rapier3d` detached limb debris + `SpringArm` 3P cam. | Mockup 11 → Tripo/Meshy `.glb` → Blender 5.2 `Bone Relative` cleanup & palette masks. |
| **4. Attrition & Barn Hangar** | Cracked-glass WGSL cockpit sparks as hull drops (*Mockup 02*); salvage enemy arms inside the `egui` Barn Hangar (*Mockup 05*). | `cockpit_crack.wgsl` post pass, eject launch, `egui` Hangar loadout serializer. | Barn Hangar `.glb` interior + walnut `M76` & Rail-Musket models. |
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
