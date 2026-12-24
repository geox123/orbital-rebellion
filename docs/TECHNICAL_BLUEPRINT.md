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

### B. The `wgpu` render pipeline in `v0.1.15`

**[Mockup 07](mockups/07_third_person_7m_mech_gameplay.jpg) sets the target for gritty semi-realism.** At shoulder height, a seven-meter Tactical Frame should fill the foreground while Infantry, doorways and the clock tower establish scale down the street. Wet cobbles catch broken reflections, cold mist softens distant roofs and warm light picks out worn armor. Preserve the faction silhouettes from [18](mockups/18_continental_militia_4_variants.jpg), [19](mockups/19_orbital_crown_futuristic_4_variants.jpg) and [20](mockups/20_direct_lineage_minuteman_vs_vanguard.jpg). The cel shading and ink outlines explored in Mockup 06 are retired.

The [game renderer](../crates/game/src/renderer.rs) draws into a linear `Rgba16Float` scene target. The headless engine supplies poses, camera and gameplay state.

1. **Directional shadows.** Outdoor Sectors support zero, one or two camera-centered cascades. The near map is 1536² with a 32 m projection radius. The far map is 1024² with a 135 m radius. The Barn Hangar uses at most one fixed 14 m projection. [Texel alignment](../crates/game/src/renderer/lighting.rs) keeps the shadows stable as the camera moves. The shadow quality in `lighting.y` selects Off, Near, Far or Ultra. Far uses a four-sample blocker search. Ultra reuses the two maps and filters a 3 × 3 neighborhood with quadratic weights and a depth correction for sloped receivers. Both searches drive nine comparison taps and fade out between 16 and 22 metres. The forward mirror uses distance to the physical camera for cascade selection and shadow softness. Each leaf uses the same wind and cutout coordinates in the main and shadow passes.
2. **Local light transport.** Either Ultra reflections or global illumination activates a [camera-local 3D field](../crates/game/src/renderer/radiance.rs). After shadow rendering, three orthographic projections inject light from current world geometry into the same grid. Each cell tracks the outgoing light and opacity of six faces independently. A compute pass adds a short-range estimate of a second diffuse bounce. Four reductions composite each face in depth order before averaging across the projected area. Global illumination gathers diffuse bounce, sky occlusion and a low-frequency mist contribution. Ultra reflections sample narrower cones on metal, glass and wet materials. See [Desktop Ultra](PERFORMANCE_ART.md#desktop-ultra) for bounds and trade-offs.
3. **Wet reflections.** On High an optional [outdoor pass](../crates/game/src/renderer/reflection.rs) mirrors the Sector and Frames across the local water plane or courtyard paving at about half the window width and height, rounded up to multiples of eight and capped at 1280 × 720. Ultra uses the forward material shader, reflected sky, tracers and particles, at window resolution up to 2560 × 1440. Its extra clip-space X flip preserves front faces. Three center-weighted reductions filter radiance and coverage together. A clamped sampler keeps highlights within the mirror. Ultra widens the filter with the projected footprint of the surface and retains more stone relief under thin water. At the Fort, the main pass fades the mirror weight in `sun_dir_reflect.w` to zero before the mirror changes from terrace to ocean height. The river and ocean use moving crests above a fixed resting waterline.
4. **Sky and surfaces.** [The sky shader](../assets/shaders/sky_crown.wgsl) moves an overcast panorama behind the Crown Ring. [The forward shader](../assets/shaders/surface.wgsl) uses nine spherical harmonic coefficients for diffuse sky light, GGX highlights and distance haze. The CPU tags each wall lantern with its cover and removes its contribution after a breach. The forward pass receives the ends of both animated sole capsules for each of up to eight visible Frames. Inside the Barn Hangar, pendant lamps and a flickering furnace warm the steel beneath cool skylight.
5. **Motion and atmosphere.** Foliage bends in the wind. [Atmospheric effects](../crates/game/src/atmosphere.rs) include rain streaks, mist, drifting leaves and chimney smoke outdoors, with dust and embers in the Barn Hangar. The renderer blends particles back to front with depth testing enabled and depth writes disabled. The [cockpit overlay](../assets/shaders/cockpit_crack.wgsl) draws after the particles when the Pilot switches to first person.
6. **Post-processing and HUD.** [Post-processing](../assets/shaders/post.wgsl) combines filmic tone mapping with optional half-resolution horizon-based ambient occlusion, bloom, edge anti-aliasing and color grading. The renderer draws `egui` last to keep HUD text sharp.

**Outdoor materials.** [Texture loading](../crates/game/src/renderer/lighting.rs) packs roughness in the linear alpha channel of each sRGB color tile. For the five photographed building and paving surfaces, the second array stores tangent normal XY, ambient occlusion and displacement. The shader reconstructs normal Z. `lighting.w` gates short parallax searches within 14 m, ray intersections behind six-over-six sashes within 28 m and [EON diffuse](https://jcgt.org/published/0014/01/06/paper.pdf) on porous outdoor surfaces. These calculations leave vertex positions and the depth buffer unchanged. A 4- or 7-step search interpolates the first crossing. Fracture pieces keep their own UVs. Particle IDs 47 and 48 select the rotating lighthouse beam and wind-driven rain.

**Frame finishes.** In the surface pass, IDs 30–37 use the eight Chassis atlases. Before mesh partitioning the loader measures [signed curvature](../crates/game/src/chassis/wear.rs) across shared positions. The color channels on these meshes carry local lens coordinates, an optic selector and the bend mask. IDs 38 and 39 refer to Gen-II and Gen-IV enamel on moving fittings. The ninth layer of the linear normal array is a [generated tile](../crates/game/src/renderer/finish.rs) with slopes in RG, scrape depth in B and paint breakup in A. The relief and gloss use local UVs with explicit gradients. The graphics switch travels in `lighting.z`. Lighting for the Barn Hangar approximates reflected windows and pendant lamps analytically. The clear coat follows the layered material approach in [Filament](https://google.github.io/filament/main/filament.html#materialsystem/clearcoatmodel). The particle shader handles booster plumes separately with material 43.

**Material authoring.** Each of the eight lineup models supplies its own atlas layer. The 28-joint decoder in `rig.rs` also loads both human uniforms. `chassis.rs` partitions Frame meshes into rigid socket parts at startup. The character renderer closes the hands around equipment attached at the wrist. These transforms affect appearance only. The headless engine retains the authoritative combat ray and collision dimensions. Standing surfaces use world-space projection. Moving fragments keep the projected texture coordinates they had at rest, including the inner faces of individual masonry pieces. The first part of each glTF material name selects its treatment. For example, `brick_`, `cobble_` and `timber_` select tiled surfaces, while `leaves_` and `blades_` enable wind motion. Keep the names in sync with `surface_kind` in `renderer/lighting.rs`. The [texture credits](../assets/textures/SOURCES.txt) list the eight diffuse and normal map pairs and the overcast sky.

**Lighting in motion.** The nearest muzzle flash and thruster pair cast short-lived light on nearby surfaces. The weapon follows the posed wrist while its tracer ends at the simulation's hit point. The reflection, shadow and tactical cameras share the same geometry for Infantry, weapons and armor. They skip the first-person hands and weapon.

**Rendering references.** [Microsoft's cascaded shadow guide](https://learn.microsoft.com/en-us/windows/win32/dxtecharts/cascaded-shadow-maps) explains the texel alignment used to keep moving shadows stable. The bloom pass draws on [LearnOpenGL's multiresolution approach](https://learnopengl.com/Guest-Articles/2022/Phys.-Based-Bloom). After reviewing [AMD's contrast adaptive sharpening](https://gpuopen.com/fidelityfx-cas/), we used the edge filter's existing samples to restore a little texture detail in low-contrast midtones. This custom filter adds no SDK dependency.

**Visual checks.** Start with High in Graphics to see both shadow cascades and wet reflections. Use the [camera capture instructions](../README.md#capture-a-camera-check) to compare the same street on foot, in chase view and from the cockpit. Check that the reticle stays readable through rain and smoke, armor keeps its surface detail in shadow and the Frame's feet meet the road during a stride.

---

### C. Rigid `.glb` Mech Rig, Analytic Two-Bone IK & Limb Loss *(Mockups 05, 07, 08, 11, 14)*

The local preview draws Frame parts from glTF models. When a Frame strides, the surface and shadow shaders apply the same thigh, shin and foot transforms. The same donor-specific geometry feeds the mirror pass. The two faction lineages share arm mounting conventions while preserving each donor's armor.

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
- **Mech locomotion & boarding:** Grounded agile walker with **short horizontal boost-dash & thruster hop** (no sustained flight); **brief ~0.4s context-key camera blend** for boarding/ejecting/core transfer plus upward ballistic eject launch.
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
