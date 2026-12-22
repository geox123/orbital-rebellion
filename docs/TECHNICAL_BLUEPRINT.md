# Orbital Rebellion — Primary-Source Technical Blueprint & Stack Decision

*Research date: December 22, 2026. Every engine version, API name, setting path, and hardware requirement below is traced directly to official primary documentation or first-party repositories (see [Section 4](#4-primary-sources--official-documentation-references)).*

---

## 1. Executive Call: The Tech Stack We Chose For You

Because you left the tech stack and tooling up to us, here is the stack grounded in **your actual PC hardware**, **a two-person GitHub workflow**, and **all 14 concept mockups**:

| Layer | Chosen Technology | Why It Fits *Orbital Rebellion* |
| :--- | :--- | :--- |
| **Game Engine** | **Godot 4.8-stable** (standard GDScript build, MIT license) | ~67 MB portable download (no installer), native `Trail3D` for thruster plumes/rail-bolts/Arc-Sabre slashes, texture mip streaming for shared RAM, 100% plain-text `.tscn`/`.gd`/`.gdshader` files for clean Git merges & AI coding, zero royalties. |
| **3D Physics** | **Native Jolt Physics 3D** (global default in Godot 4.7/4.8) | Fast, rock-solid rigid-body debris, limb detachment, and kinematic character queries out of the box via `physics/3d/physics_engine = "Jolt Physics"`. |
| **3D Modeling & Rigging** | **Blender 5.2 LTS** *(already installed locally)* + Image-to-3D `.glb` blockout (**Tripo 3D** / **Meshy**) | Turn Mockup 11 sheets into quick `.glb` blockout proxies, then clean/segment rigid armor plates & bone-parent in Blender 5.2 (`Object > Parent > Bone Relative`) so steel never bends rubberily. |
| **AI Companion & Bots** | **LimboAI `v1.9.0`** (C++ GDExtension) + Dual-Map `NavigationServer3D` | Combines event-driven `LimboHSM` states (`FOLLOW`, `GUARD`, `SUPPRESS`, `HOLD`, `EMBARK`) with visual `BehaviorTree` combat trees (`BTState`) across separate `1.8m` pilot and `7.0m` mech navigation maps. |
| **Co-Op Networking** | **Godot High-Level Multiplayer** + **GodotSteam `v4.24`** (`SteamMultiplayerPeer`) | Peer-to-peer co-op over Valve's **SteamNetworkingSockets** relay (zero port forwarding or paid servers) paired with 24v24 AI bots for *Battlefield*-scale firefights. |
| **Appalachian Terrain & Forests** | **Terrain3D `v1.1.0-stable`** + chunked **`MultiMeshInstance3D`** | GPU clipmap terrain up to `65.5 × 65.5 km` with 10 LOD levels for hills and foliage, 32 texture sets, and single-draw-call instanced autumn pine/maple groves. |
| **Visual Style Target** | **"Illustrated Gritty" Toon-PBR Hybrid** *(Mockup 06 Left + Mockup 11 Silhouettes)* | Built-in `DIFFUSE_TOON` / `SPECULAR_TOON` + `next_pass` inverted-hull outlines + procedural `shader_type sky;` Orbital Crown ring. Delivers crisp heroic readability at ~3–4× faster asset velocity than photorealism. |
| **Audio** | **Godot 4.8 Adaptive Audio** (`AudioStreamInteractive` + `AudioStreamSynchronized` + `AudioStreamPolyphonic`) | Beat-locked exploration/combat stems, high-voice-count gunfire/mech foley, and an audio bus with `AudioEffectBandPassFilter` + `AudioEffectDistortion` for Knox's brass-lantern radio voice. |
| **Version Control** | **Git + Git LFS** on [`geox123/orbital-rebellion`](https://github.com/geox123/orbital-rebellion) | Binary assets (`.glb`, `.blend`, `.png`, `.wav`, `.ogg`, `.exr`) in LFS; one `.tscn` per component so you and your friend rarely touch the same file. |

---

### Host Hardware Audit & Engine Tradeoff Matrix

Audited on your development PC (`Windows`, **`AMD Ryzen 9 8945HS` 8C/16T**, **`15.3 GB` usable RAM shared with iGPU**, **`AMD Radeon 780M` integrated GPU**, **`30.0 GB` free on `C:`**, with **`Blender 5.2`** and **`Unity 6000.5.0f1`** already installed):

| Engine | Official Spec / Disk Reality | Fit for This PC & 2-Friend Team | Verdict |
| :--- | :--- | :--- | :--- |
| **Godot 4.8-stable + Jolt** | ~66.8 MB zip (GDScript) or ~96.6 MB (.NET); MIT license (0% royalties); mip-level streaming saves shared VRAM. | **Best fit.** Leaves >29 GB free disk, launches in ~2 seconds, runs smoothly on Radeon 780M, plain-text scenes merge cleanly in GitHub and are ideal for AI-assisted iteration. | **CHOSEN PRIMARY** |
| **Unity 6 (`6000.5.0f1`) + URP** | Already installed! No 32 GB RAM / 8 GB discrete VRAM editor floor; URP supports DX11/12/Vulkan; free under **$200,000** trailing 12-month Total Finances; includes `UnityYAMLMerge`. | **Viable Plan B.** Larger project `Library/` caches eat into 30 GB free disk and `.unity`/`.prefab` GUID merges are heavier than Godot's `.tscn` files—pick only if your friend already prefers C# in Unity. | Solid Plan B |
| **Unreal Engine 5** | Official Epic docs recommend **32 GB+ RAM** and **8 GB+ VRAM DX12 GPU** (SM6 required for Nanite/Lumen/VSM), plus a massive multi-tens-of-GB install + DDC shader caches (Epic lists 256 GB SSD baseline). | **Poor fit for current hardware.** Would exhaust your `30 GB` free disk and stall on `15.3 GB` shared RAM / integrated 780M during shader compilation. | Ruled Out |
| **WebGPU / Three.js** | Tiny runtime, zero install; great for browser demos. | Lacks a turnkey Jolt physics + visual animation/navmesh/terrain editor for an agile FPS + 7m mech + AI companion game. | Not Recommended |

---

## 2. System-by-System Engineering Breakdown (All 14 Mockups)

```mermaid
flowchart TD
    Director["PlayerDirector (Possession & Authority Sync)"]
    Pilot["PilotCharacterBody3D (1.8m · Wall-Run & Grapple)"]
    Mech["MechChassis3D (7.0m · Modular Rig & Limb Hitboxes)"]
    Knox["KnoxLanternCore (Persistent Resource · Memory & Banter)"]
    NavPilot["NavMap A (1.8m Balconies & Interiors)"]
    NavMech["NavMap B (7.0m Courtyards & Streets)"]
    AI["LimboAI (LimboHSM + BehaviorTree Combat)"]
    Cam["CameraRig (SpringArm3D 3P / Diegetic Cockpit 1P)"]
    PiP["Throttled SubViewport PiP (480x270 UPDATE_ONCE)"]

    Director -->|"On Foot"| Pilot
    Director -->|"Piloting"| Mech
    Director -->|"Live Map Hotswap"| PiP
    Knox -.->|"Docked in Chest Socket"| Mech
    Knox -.->|"Carried in Hands During Swap"| Pilot
    Mech --> AI
    Pilot --> NavPilot
    AI --> NavMech
    Mech --> Cam
```

---

### A. Agile Pilot FPS Movement & Gunplay *(Mockups 01, 12)*

- **Kinematic Controller (`CharacterBody3D`):** Drive wall-running, sliding, double-jumping, and mantling through script-controlled `move_and_slide()` velocity states (`GROUND`, `AIR`, `WALLRUN`, `MANTLE`, `GRAPPLE`).
- **Wall-Run Detection:** Remember Godot's official rule—`is_on_wall()` and `get_wall_normal()` only update *after* `move_and_slide()` and return `Vector3.ZERO` when not actively pressing into geometry. Pair them with left/right volumetric **`ShapeCast3D`** probes (more forgiving than single rays on uneven colonial stone walls and brick foundry pillars) to enter wall-run cleanly.
- **Grapple & Mantle Sweeps:**
  - Grapple target acquisition: forward **`RayCast3D`** checking grappleable anchor layers (chimneys, barn eaves, balcony railings, and friendly/enemy 7m mech chest hatches).
  - Mantle/vault detection: dual chest-height + head-height `ShapeCast3D` sweeps to detect colonial stone walls and balcony ledges smoothly.
- **Weapon Feel (`M76 Minuteman Rifle`):** Keep the walnut-and-gunmetal viewmodel on its own tight FOV/clip layer or `SpringArm`-free camera child rig so it never clips into walls; use Godot 4.8's native **`Trail3D`** for high-visibility rail-musket tracers.

---

### B. 7m Modular Mech Architecture, Limb Loss & Barn Hangar *(Mockups 05, 07, 08, 11, 14)*

- **Hard-Surface Rigid Rigging (No Rubbery Metal!):** In **Blender 5.2**, select each rigid armor segment (upper arm, forearm, pauldron, shin, chest cowl) in Object Mode → `Shift`-select the Armature → Pose Mode → select target bone → `Ctrl+P` → **`Bone Relative`**. Unlike organic *Armature Deform* weights, `Bone Relative` gives **100% rigid mechanical tracking** and survives rest-pose edits without snapping offsets.
- **Modern Godot 4.8 IK Stack (Important API Update):** **`SkeletonIK3D` is deprecated** in Godot 4.6–4.8. Use the native **`SkeletonModifier3D`** family instead:
  - **`TwoBoneIK3D`** (inherits `IKModifier3D < SkeletonModifier3D`): analytical two-bone arm aiming & ground-adapted foot placement.
  - **`LookAtModifier3D`**: tracks the *Minuteman*'s tricorn-cowl sensor head or *Royal Dragoon*'s fencing-mask dome toward enemies.
  - **`PhysicalBoneSimulator3D` + `PhysicalBone3D`**: drives physics recoil/ragdoll transitions on crippled frames (placed *after* IK modifiers in the scene tree).
- **Modular Limb-Loss & Salvage (`BoneAttachment3D` + `MechLimbResource`):**
  - Mount interchangeable left arm, right arm, head cowl, shoulder shroud, and primary weapon under **`BoneAttachment3D`** sockets driven by serializable `MechLimbResource` data (`limb_type`, `faction_origin`, `max_hp`, `current_hp`, `weapon_scene`, `mesh_scene`).
  - When a limb hits `0%` (e.g., *Captured Noble Mk.IV* right arm or left shoulder pauldron), swap the socket off, spawn a detached **`RigidBody3D`** tumbling under Jolt physics, trigger **`GPUParticles3D`** smoke/spark emitters on the torn socket, and update the HUD paper-doll instantly.
  - **Bonus for Mockup 14 (*"Last Shooting"* Finale):** Because the head and left arm are already detachable socket nodes, staging the iconic **headless, left-armless vertical sacrifice shot** requires zero bespoke hero animation hacks—just detach both sockets, trigger socket sparks, overload the chest Lantern Core emissive material, and rotate the surviving right arm `TwoBoneIK3D` target 90° skyward!
- **Barn Hangar Loadout UI *(Mockup 05)*:** Because every mech loads directly from a `Dictionary` of `MechLimbResource` items, the Barn Hangar screen simply reads/mutates the same data structure—bolt a white-and-gold *Royal Dragoon* arm straight onto a navy *Minuteman* torso using the exact same code path as live field damage.

---

### C. Dual `[V]` Camera System: 3rd-Person Scale Cam ↔ Damaged Cockpit *(Mockups 02, 07, 10)*

- **3rd-Person Over-the-Shoulder (`SpringArm3D` + `Camera3D`):** Configure `SpringArm3D` `collision_mask` to **environment layers only** (never infantry or debris) so narrow colonial alleys never snap the camera inside the mech's shoulder. Fire a center-screen convergence `RayCast3D` from the `Camera3D` forward so the mech's handheld Rail-Musket always hits what the reticle touches despite parallax offset.
- **1st-Person Panoramic Cockpit *(Mockup 02)*:** Avoid rendering multiple live 3D `SubViewport` screens inside the cockpit—each active 3D `SubViewport` triggers a full extra render pass (culling, geometry, draw calls), which can hurt frame times on the Radeon 780M iGPU. Instead:
  - Toggle the `Camera3D` directly to an internal cockpit mount inside the same 3D scene pass.
  - Overlay a lightweight 3D cockpit frame + crisp 2D **`CanvasItem` `.gdshader`** for spiderwebbed glass cracks, RGB chromatic aberration, and static glitch bands driven by a single uniform (`hull_damage_ratio: float` from `0.0` to `1.0`).
  - Place physical amber spark `GPUParticles3D` overhead and animate the yellow-and-black `LIBERTY OR EJECT` pull handle as hull drops below `25%`.

---

### D. Knox & The Portable Brass "Lantern" AI Core *(Mockups 12, 13, 14)*

- **Decoupled Soul vs. Body (`KnoxLanternCore` Resource):**
  - Store Knox's personality state, bond level, unlocked barks, callsign, and combat memory in a **persistent `Resource` (`KnoxCoreResource`)** rather than on any mech node.
  - **4-State Core Transfer Loop *(Mockup 13)*:**
    1. `DOCKED_ACTIVE` (inside current `MechChassis3D` chest cradle)
    2. `EJECTED_CARRIED` (held in the pilot's hands as a glowing brass cylinder with its own mini flashlight/emissive lens & voice playback!)
    3. `INSERTING` (short animated lock-in into a kneeling captured chassis's open round chest hatch)
    4. `BOOTING_NEW_CHASSIS` (re-binds Knox's `LimboAI` brain to the new frame's weapons/hull integrity—even commenting on the switch from a rugged *Minuteman* to a fancy *Royal Dragoon*!).
- **Dual-Scale Pathfinding (`NavigationServer3D` — CRITICAL Official Rule):**
  - Official Godot docs explicitly warn **NOT to stack overlapping `1.8m` and `7.0m` navmeshes inside the same navigation map**, because merging differing actor clearances corrupts pathfinding!
  - Instead, create **two completely separate navigation maps**:
    1. **Pilot Map (default `World3D` map):** `agent_radius = 0.4`, `agent_height = 1.8`, `agent_max_climb = 0.4`, `agent_max_slope = 45.0` — lets human bots climb foundry stairs and run narrow 2nd-story balconies.
    2. **Mech Map (custom `NavigationServer3D.map_create()`):** `map_set_up(rid, Vector3.UP)` → `map_set_active(rid, true)` → assign mech `NavigationRegion3D` regions via `region_set_map(region_rid, mech_map_rid)` with `agent_radius = 1.8`, `agent_height = 7.0`, `agent_max_climb = 0.8`, `agent_max_slope = 35.0` — cleanly restricts 7m mechs to courtyards, streets, and covered bridges without squeezing into barns.
    3. Assign each `NavigationAgent3D` via `set_navigation_map(map_rid)`. *(Remember: `NavigationServer3D` updates are deferred until the end of the physics frame.)*
- **AI Decision Brain (`LimboAI v1.9.0`):**
  - Top-level **`LimboHSM`** driven by the pilot's `[Q]` tactical wheel (`FOLLOW`, `GUARD`, `SUPPRESS`, `HOLD`, `EMBARK`, `LAST_STAND`), with each state wrapping a **`BTState`** ticking a modular `BehaviorTree` (`BTAction`/`BTCondition`/`BTDecorator`).
  - *(Simpler alternative if you prefer zero C++ GDExtension binaries: **Beehave `v2.9.3`** pure GDScript addon.)*
- **Radio Voice DSP & Event Barks:**
  - Route Knox's voice lines through a dedicated `"KnoxRadio"` audio bus containing **`AudioEffectBandPassFilter`** (telephone/radio EQ sweep) + subtle **`AudioEffectDistortion`** (`lofi`/`overdrive` scaled by hull damage!).

---

### E. *Battlefield* Combined-Arms Conquest & Live Unit-Switching *(Mockup 09)*

- **Recommended Scope for Two Friends:** Target **2–4 Player Online Co-Op + 24v24 AI Bots** first rather than 64-player dedicated PvP servers. You get the full chaotic *Concord Valley* combined-arms spectacle (*Mockup 09*) on day one without needing global matchmaking infrastructure or anti-cheat.
- **Zero-Server Steam Co-Op (`GodotSteam v4.24` + `SteamMultiplayerPeer`):**
  - Uses Valve's **SteamNetworkingSockets** P2P relay backbone (`create_host(virtual_port)` / `create_client(host_steam_id, virtual_port)`) with **zero port forwarding** and reliable/unreliable ordered channels matching Godot's `@rpc` API.
- **Pawn Possession & Authority Transfer Caveat:**
  - Official Godot docs warn that **`Node.set_multiplayer_authority(id)` does NOT auto-replicate** to remote peers and does **not** propagate to newly added child nodes.
  - Whenever a player ejects, hot-boards a captured chassis, or uses the tactical map to hot-swap into an active 7m frame, execute the swap through an authoritative **server `@rpc("any_peer", "call_local", "reliable")`** on `PlayerDirector` that validates availability, reassigns authority on *both* peers explicitly (or via `MultiplayerSpawner.spawn_function`), and syncs the new owner ID via `MultiplayerSynchronizer`.
- **Cheap Live Tactical PiP Preview *(Mockup 09)*:**
  - Give the overhead map's Picture-in-Picture preview card a low-resolution `SubViewport` (`480×270`, shared `world_3d`) set to **`UPDATE_ONCE`** triggered by a timer at **10–15 Hz** (and `UPDATE_DISABLED` whenever the map is closed!). It looks totally live on the HUD while consuming a fraction of the GPU budget on a Radeon 780M.

---

### F. Appalachian Hollows vs. Gilded Orbital Crown Pipeline *(Mockups 01, 04, 06, 11)*

- **Modular Architectural Kit (`2m / 3.5m / 7m` Grid):** Because every mech is exactly `7.0m`, build colonial brick rowhouses, timber barns, stone walls (`1.2m` pilot cover), foundry balconies (`3.5m` 2nd-story floor), and covered bridges on clean metric snaps inside Blender 5.2 using **Godot's automatic import node suffixes**:
  - `-col` / `-convcol` for visible static walls and props.
  - `-colonly` / `-convcolonly` for simplified invisible collision shells on detailed brick facades.
  - `-rigid` for destructible crates/barrels.
  - `-occ` / `-occonly` for `Occluder3D` boxes inside town buildings (major FPS win!).
  - `loop` / `cycle` on Blender NLA actions for idle/walk/run cycles.
- **Direct `.blend` vs. `.glb` Strategy:** Godot 4 natively reads `.blend` files by invoking Blender's glTF 2.0 exporter (`filesystem/import/blender/blender_path`, `filesystem/import/blender/enabled`), which is awesome for solo iteration—but **export final checked-in assets as `.glb`** so your friend can open the repo even if their Blender path differs.
- **Image-to-3D Speedrun (`Tripo 3D v3` / `Meshy` → Blender 5.2):** Feed clean front/side turnaround views from Mockup 11 into Tripo 3D (`POST /v3/mesh/segment` for semantic+geometry part splitting + `glb` download) or Meshy to get rapid 3D blockout proxies, then clean edges, set rigid bone parenting in Blender 5.2, and apply Godot's toon/PBR materials. *(Tripo 3D retains task assets for 7 days, so download `.glb` files into Git LFS immediately.)*
- **Terrain & Autumn Forests:**
  - **`Terrain3D v1.1.0-stable`** handles rolling Appalachian hollows, muddy farmyards, riverbanks, and up to 32 texture sets on a GPU clipmap mesh with 10 LOD levels.
  - **`MultiMeshInstance3D`** draws thousands of pine and autumn maple trees in single draw calls (split the valley into regional chunks with accurate `custom_aabb` so Godot frustum-culls offscreen forests properly!).
- **Near-Zero-Cost Orbital Crown Skybox (`Sky` + `shader_type sky;`):** Render the giant gilded orbital ring spanning the daytime/twilight sky (*Mockups 01 & 04*) purely inside a procedural sky shader (`if (AT_CUBEMAP_PASS)` uses a cheap gradient for reflections; visible pass renders the ring arc, twinkling station lights, and descending white-gold re-entry trails).
- **Stylized "Illustrated Gritty" Materials:** Start with `StandardMaterial3D` (`DIFFUSE_TOON` + `SPECULAR_TOON` roughness-tuned bands) chained with a `next_pass` unshaded inverted-hull outline shader—high visual impact at minimal authoring time.
- **Adaptive Soundtrack & SFX:** Pair **`AudioStreamSynchronized`** (layered Appalachian acoustic/fiddle exploration stems + heavy industrial brass/percussion combat stems locked in sync) inside **`AudioStreamInteractive`** (smooth bar-quantized transitions when dropping from stealth into a mech ambush), plus **`AudioStreamPolyphonic`** for crisp multi-voice rail-musket/impact SFX.

---

## 3. Two-Friend Collaboration Workflow & 6-Milestone Roadmap

### Repository Layout & Git LFS Rules (Zero Merge Collisions)

```text
orbital-rebellion/
├── .gitattributes          # Git LFS rules for *.glb, *.blend, *.png, *.wav, *.ogg, *.exr
├── docs/                   # Mockups, design notes, TECHNICAL_BLUEPRINT.md
├── game/                   # Godot 4.8 project root (keeps website GitHub Pages untouched!)
│   ├── project.godot       # physics/3d/physics_engine="Jolt Physics"
│   ├── actors/
│   │   ├── pilot/          # pilot.tscn, pilot_controller.gd, grapple.gd
│   │   ├── mechs/          # minuteman.tscn, royal_dragoon.tscn, modular_limb.gd
│   │   └── knox/           # knox_core_resource.gd, knox_lantern.tscn, ai_trees/
│   ├── systems/
│   │   ├── director/       # player_director.gd, possession_sync.gd
│   │   ├── camera/         # cockpit_overlay.tscn, glass_crack.gdshader
│   │   └── audio/          # adaptive_music.tres, knox_radio_bus.tres
│   ├── maps/
│   │   ├── greybox_courtyard.tscn
│   │   └── concord_valley/ # Terrain3D regions, modular Colonial kit, Dual NavMaps
│   └── assets/             # .glb meshes, textures, audio (tracked by Git LFS)
```

Initialize Git LFS before committing game assets:
```bash
git lfs track "*.glb" "*.blend" "*.png" "*.wav" "*.ogg" "*.exr"
git add .gitattributes && git commit -m "Configure Git LFS for game assets"
```

### 6-Milestone Vertical Slice Roadmap (Built in Parallel by Two Friends)

| Milestone | Playable Goal | Friend A (Gameplay / Systems) | Friend B (World / Art / Story) |
| :--- | :--- | :--- | :--- |
| **1. Weekend Greybox** | Run, wall-run, and grapple in one courtyard; hop in/out of a 7m box-mech; pull a glowing cylinder core out and drop it into a second box-mech. | `CharacterBody3D` pilot controller + grapple + `PlayerDirector` possession + `KnoxCoreResource` stub. | `2m / 3.5m / 7m` colonial foundry courtyard greybox + simple sky ring shader test. |
| **2. Knox Comes Alive** | Knox autonomously fights a target dummy in the courtyard while you flank on the 2nd-story balcony (*Mockup 12*). | Dual `NavigationServer3D` maps (`1.8m` vs `7.0m`) + `LimboAI` HSM/BT (`FOLLOW`, `GUARD`, `SUPPRESS`, `EMBARK`). | Combat bark script + 15 recorded placeholder voice lines through `"KnoxRadio"` DSP bus. |
| **3. Original 7m Heroes** | Swap greyboxes for real Bandai-safe *Minuteman Mk.III* and *Royal Dragoon* frames with detachable limbs (*Mockups 11, 13*). | `BoneAttachment3D` limb HP, detached `RigidBody3D` debris, `TwoBoneIK3D` aiming, `[V]` 1P/3P camera toggle. | Mockup 11 → Tripo/Meshy `.glb` → Blender 5.2 rigid bone-parenting + toon-outline material pass. |
| **4. Attrition & Hangar** | Cockpit cracks/sparks as hull drops (*Mockup 02*); salvage destroyed enemy arms in the Barn Hangar (*Mockup 05*). | Cracked-glass `CanvasItem` `.gdshader`, ejection sequence, `MechLimbResource` hangar UI. | Colonial Barn Hangar interior `.tscn` + walnut `M76` & Rail-Musket models. |
| **5. Co-Op & Concord Valley** | Play 2-player Steam P2P co-op across an autumn Appalachian town with capture flags and 24v24 bots (*Mockup 09*). | `GodotSteam` `SteamMultiplayerPeer`, replicated possession RPCs, throttled `UPDATE_ONCE` PiP map. | `Terrain3D` valley + `MultiMeshInstance3D` autumn forest + brick mill, bridge & crashed carrier. |
| **6. "Last Shooting" Vertical Slice** | Polish the vertical slice ending with a playable tribute to Mockup 14's headless, one-armed skyward beam! | Scripted finale sequence (detach head/left arm sockets, throw pilot clear, vertical `Trail3D` beam). | Star-fort rampart setpiece, flagship sky mesh, `AudioStreamInteractive` finale cue. |

---

## 4. Primary Sources & Official Documentation References

### Engines, Physics & Hardware Specs
1. Godot 4.8-stable Release Announcement (Dec 10, 2026): https://godotengine.org/article/godot-4-8-putting-all-the-pieces-together/
2. Godot Engine GitHub Releases (`4.8-stable`, `4.7.2-stable`, MIT License): https://github.com/godotengine/godot/releases/tag/4.8-stable
3. Godot 4.7 Release Notes: https://godotengine.org/article/godot-4-7-lights-camera-action/
4. Godot Docs — Using Jolt Physics (`physics/3d/physics_engine`): https://docs.godotengine.org/en/stable/tutorials/physics/using_jolt_physics.html
5. Epic Games — Unreal Engine 5 Hardware & Software Specifications: https://dev.epicgames.com/documentation/en-us/unreal-engine/hardware-and-software-specifications
6. Unity 6 (`6000.5`) — System Requirements: https://docs.unity3d.com/6000.5/Documentation/Manual/system-requirements.html
7. Unity 6 (`6000.5`) — URP Requirements: https://docs.unity3d.com/6000.5/Documentation/Manual/urp-requirements.html
8. Unity 6 (`6000.5`) — Smart Merge (`UnityYAMLMerge`): https://docs.unity3d.com/6000.5/Documentation/Manual/SmartMerge.html
9. Unity Official Licensing & Personal Threshold: https://unity.com

### Gameplay, Rigging, Cameras, Shaders & Audio (Godot 4 Docs)
10. `CharacterBody3D`: https://docs.godotengine.org/en/stable/classes/class_characterbody3d.html
11. `RayCast3D` / `ShapeCast3D`: https://docs.godotengine.org/en/stable/classes/class_raycast3d.html · https://docs.godotengine.org/en/stable/classes/class_shapecast3d.html
12. `Skeleton3D` & `BoneAttachment3D`: https://docs.godotengine.org/en/stable/classes/class_skeleton3d.html · https://docs.godotengine.org/en/stable/classes/class_boneattachment3d.html
13. `SkeletonModifier3D`, `TwoBoneIK3D`, `LookAtModifier3D`, `PhysicalBoneSimulator3D` (`SkeletonIK3D` deprecated): https://docs.godotengine.org/en/stable/classes/class_skeletonmodifier3d.html · https://docs.godotengine.org/en/stable/classes/class_twoboneik3d.html · https://docs.godotengine.org/en/stable/classes/class_lookatmodifier3d.html · https://docs.godotengine.org/en/stable/classes/class_physicalbonesimulator3d.html
14. `SpringArm3D`, `Camera3D`, `SubViewport`: https://docs.godotengine.org/en/stable/classes/class_springarm3d.html · https://docs.godotengine.org/en/stable/classes/class_camera3d.html · https://docs.godotengine.org/en/stable/classes/class_subviewport.html
15. `StandardMaterial3D` / `BaseMaterial3D` / `Material.next_pass`: https://docs.godotengine.org/en/stable/classes/class_standardmaterial3d.html · https://docs.godotengine.org/en/stable/classes/class_basematerial3d.html · https://docs.godotengine.org/en/stable/classes/class_material.html
16. Spatial, CanvasItem & Sky Shader References: https://docs.godotengine.org/en/stable/tutorials/shaders/shader_reference/spatial_shader.html · https://docs.godotengine.org/en/stable/tutorials/shaders/shader_reference/canvas_item_shader.html · https://docs.godotengine.org/en/stable/tutorials/shaders/shader_reference/sky_shader.html
17. Adaptive Audio (`AudioStreamInteractive`, `AudioStreamSynchronized`, `AudioStreamPolyphonic`) & Radio DSP (`AudioEffectBandPassFilter`, `AudioEffectDistortion`): https://docs.godotengine.org/en/stable/classes/class_audiostreaminteractive.html · https://docs.godotengine.org/en/stable/classes/class_audiostreamsynchronized.html · https://docs.godotengine.org/en/stable/classes/class_audiostreampolyphonic.html · https://docs.godotengine.org/en/stable/classes/class_audioeffectbandpassfilter.html · https://docs.godotengine.org/en/stable/classes/class_audioeffectdistortion.html

### Navigation, AI, Multiplayer, Pipeline & Terrain
18. Dual-Scale Navigation (`NavigationMesh`, `NavigationServer3D`, `NavigationMaps`, `NavigationLayers`): https://docs.godotengine.org/en/stable/classes/class_navigationmesh.html · https://docs.godotengine.org/en/stable/classes/class_navigationserver3d.html · https://docs.godotengine.org/en/stable/tutorials/navigation/navigation_using_navigationmaps.html · https://docs.godotengine.org/en/stable/tutorials/navigation/navigation_using_navigationlayers.html
19. LimboAI (`v1.9.0`, C++ GDExtension BT + HSM): https://github.com/limbonaut/limboai
20. Beehave (`v2.9.3`, pure GDScript BT): https://github.com/bitbrain/beehave
21. Godot High-Level Multiplayer & `Node.set_multiplayer_authority`: https://docs.godotengine.org/en/stable/tutorials/networking/high_level_multiplayer.html · https://docs.godotengine.org/en/stable/classes/class_multiplayerspawner.html · https://docs.godotengine.org/en/stable/classes/class_multiplayersynchronizer.html
22. GodotSteam (`v4.24`, Steamworks SDK `1.65`, `SteamMultiplayerPeer`): https://github.com/GodotSteam/GodotSteam · https://godotsteam.com/
23. Blender 5.2 LTS & Rigid Bone Parenting (`Bone` / `Bone Relative`): https://www.blender.org/download/releases/5-2/ · https://docs.blender.org/manual/en/latest/animation/armatures/skinning/parenting.html
24. Godot 3D Scene Import Formats & Node Suffixes (`-col`, `-convcol`, `-colonly`, `-rigid`, `-occ`, `loop`): https://docs.godotengine.org/en/stable/tutorials/assets_pipeline/importing_3d_scenes/available_formats.html · https://docs.godotengine.org/en/stable/tutorials/assets_pipeline/importing_3d_scenes/node_type_customization.html
25. Terrain3D (`v1.1.0-stable`) & `MultiMeshInstance3D`: https://github.com/TokisanGames/Terrain3D · https://docs.godotengine.org/en/stable/classes/class_multimeshinstance3d.html
26. Git LFS Documentation: https://git-lfs.com/
27. Tripo 3D API v3 (Mesh Segmentation & Rigging) & Meshy OpenAPI: https://platform.tripo3d.ai/docs · https://docs.meshy.ai/
