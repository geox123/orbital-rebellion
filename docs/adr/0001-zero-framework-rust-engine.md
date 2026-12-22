# Zero-framework custom Rust engine

We chose to build *Orbital Rebellion* on a bespoke ~15-crate pure-Rust micro-engine (`winit 0.30.13`, `wgpu 30.0.2`, `egui 0.38.1`, `glam 0.33`, `hecs 0.11.2`, `rapier3d 0.36.1`, `rerecast 0.5` + `polyanya 0.18.0`, `gltf 1.4.1`, `kira 0.12.6`, `renet` + `steamworks`) with **Blender 5.2 LTS** as the level and asset editor instead of adopting a full third-party game engine. This gives us full ownership, zero royalties, fast native performance on the development machine's `AMD Radeon 780M` / `15.3 GB` shared RAM, and a small Cargo `target/` footprint inside `30.0 GB` free disk, while keeping the entire codebase plain-text for two-person Git collaboration and AI-assisted development.

## Considered Options

- **Godot 4.8-stable + native Jolt Physics 3D:** Rejected because the team explicitly prioritized pure-Rust performance and avoiding third-party engine runtime bloat.
- **Stripped-down code-only Bevy 0.20:** Rejected because even with default features disabled it pulls ~300 transitive crates, creates an 8 to 12 GB `target/` cache, and undergoes frequent breaking `0.2x` API churn.
- **Unreal Engine 5 / Unity 6 (`6000.5.0f1`):** UE5 exceeds the development machine's free disk (`30 GB`) and RAM (`15.3 GB` shared); Unity carries non-Rust scripting layers and heavier scene-merge friction.

## Consequences

- We own rendering, rigid hierarchy animation, analytic two-bone IK, offline `.nav` baking, and snapshot networking upfront, trading slower initial bootstrapping for permanent simplicity and zero engine lock-in.
- We must keep `wgpu` (`30.0.2`), `winit` (`0.30.13`), `glam` (`0.33`), and `rerecast` (`0.5`) pinned until `egui-wgpu`, `egui-winit`, and `polyanya` update their upstream constraints.
