mod combat_visuals;
mod renderer;
mod watcher;

use std::collections::HashSet;
use std::env;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use combat_visuals::{DynamicMeshes, ViewmodelState, build_combat_visuals};
use glam::{Mat4, Vec3, Vec4};
use orbital_rebellion_engine::{
    CombatEvent, DroppedWeaponSnapshot, FIXED_DT, HeadlessSimulation, PilotInput, PilotSnapshot,
    PilotTuning, SectorScene, TraversalState, WeaponCatalog, WeaponSpec,
};
use renderer::{CameraView, FrameStatus, GpuRenderer};
use watcher::{AssetWatcher, ChangedAssets};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

const MAX_FRAME_DT: f32 = 0.1;

struct AssetPaths {
    sky_shader: PathBuf,
    toon_shader: PathBuf,
    pilot_tuning: PathBuf,
    weapons_tuning: PathBuf,
    courtyard_scene: PathBuf,
}

impl AssetPaths {
    fn resolve() -> Self {
        let root = if PathBuf::from("assets/scenes/colonial_courtyard.glb").exists() {
            PathBuf::from(".")
        } else {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
        };
        Self {
            sky_shader: root.join("assets/shaders/sky_crown.wgsl"),
            toon_shader: root.join("assets/shaders/toon_outline.wgsl"),
            pilot_tuning: root.join("assets/tuning/pilot.ron"),
            weapons_tuning: root.join("assets/tuning/weapons.ron"),
            courtyard_scene: root.join("assets/scenes/colonial_courtyard.glb"),
        }
    }
}

struct AppState {
    window: Arc<Window>,
    renderer: GpuRenderer,
    egui_ctx: egui::Context,
    egui_state: egui_winit::State,
    sim: HeadlessSimulation,
    watcher: AssetWatcher,

    keys: HashSet<KeyCode>,
    cursor_captured: bool,
    fire_held: bool,
    pending_look: (f32, f32),
    jump_queued: bool,
    grapple_queued: bool,
    reload_queued: bool,
    interact_queued: bool,

    dynamic_meshes: DynamicMeshes,
    hit_marker_timer: f32,
    kill_marker_timer: f32,

    prev_snap: PilotSnapshot,
    accumulator: f32,
    last_frame: Instant,
    start_time: Instant,
    fps_smooth: f32,
    frames_rendered: u64,
    toast: Option<(String, Instant)>,
}

struct App {
    paths: AssetPaths,
    smoke_test_frames: Option<u64>,
    state: Option<AppState>,
    init_error: Option<String>,
}

impl App {
    fn new(paths: AssetPaths, smoke_test_frames: Option<u64>) -> Self {
        Self {
            paths,
            smoke_test_frames,
            state: None,
            init_error: None,
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() || self.init_error.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Orbital Rebellion — Pilot Courtyard Slice")
            .with_inner_size(LogicalSize::new(1280.0, 720.0));
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                self.init_error = Some(format!("create_window failed: {e}"));
                event_loop.exit();
                return;
            }
        };

        let scene = match SectorScene::load_glb(&self.paths.courtyard_scene) {
            Ok(s) => s,
            Err(e) => {
                self.init_error = Some(e.to_string());
                event_loop.exit();
                return;
            }
        };
        let tuning = match PilotTuning::load_ron(&self.paths.pilot_tuning) {
            Ok(t) => t,
            Err(e) => {
                self.init_error = Some(e.to_string());
                event_loop.exit();
                return;
            }
        };
        let weapons = match WeaponCatalog::load_ron(&self.paths.weapons_tuning) {
            Ok(w) => w,
            Err(e) => {
                self.init_error = Some(e.to_string());
                event_loop.exit();
                return;
            }
        };
        let renderer = match GpuRenderer::new(
            Arc::clone(&window),
            &scene,
            &self.paths.sky_shader,
            &self.paths.toon_shader,
        ) {
            Ok(r) => r,
            Err(e) => {
                self.init_error = Some(e);
                event_loop.exit();
                return;
            }
        };

        let egui_ctx = egui::Context::default();
        let egui_state = egui_winit::State::new(
            egui_ctx.clone(),
            egui::ViewportId::ROOT,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            None,
            None,
        );

        let sim = HeadlessSimulation::with_weapons(&scene, tuning, weapons);
        let prev_snap = sim.snapshot();
        let watcher = AssetWatcher::new(
            self.paths.sky_shader.clone(),
            self.paths.toon_shader.clone(),
            self.paths.pilot_tuning.clone(),
            self.paths.weapons_tuning.clone(),
            self.paths.courtyard_scene.clone(),
        );

        self.state = Some(AppState {
            window,
            renderer,
            egui_ctx,
            egui_state,
            sim,
            watcher,
            keys: HashSet::new(),
            cursor_captured: false,
            fire_held: false,
            pending_look: (0.0, 0.0),
            jump_queued: false,
            grapple_queued: false,
            reload_queued: false,
            interact_queued: false,
            dynamic_meshes: DynamicMeshes::default(),
            hit_marker_timer: 0.0,
            kill_marker_timer: 0.0,
            prev_snap,
            accumulator: 0.0,
            last_frame: Instant::now(),
            start_time: Instant::now(),
            fps_smooth: 60.0,
            frames_rendered: 0,
            toast: None,
        });
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(state) = self.state.as_mut() else {
            return;
        };

        let _ = state.egui_state.on_window_event(&state.window, &event);

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => state.renderer.resize(size.width, size.height),
            WindowEvent::Focused(false) => {
                set_cursor_capture(&state.window, &mut state.cursor_captured, false);
                state.keys.clear();
                state.fire_held = false;
            }
            WindowEvent::MouseInput {
                state: btn_state,
                button: MouseButton::Left,
                ..
            } => {
                if btn_state == ElementState::Pressed {
                    if self.smoke_test_frames.is_none() && !state.cursor_captured {
                        set_cursor_capture(&state.window, &mut state.cursor_captured, true);
                    } else if state.cursor_captured {
                        state.fire_held = true;
                    }
                } else {
                    state.fire_held = false;
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => {
                if state.cursor_captured {
                    state.grapple_queued = true;
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    match event.state {
                        ElementState::Pressed => {
                            if code == KeyCode::Escape {
                                set_cursor_capture(&state.window, &mut state.cursor_captured, false);
                                state.fire_held = false;
                            } else if code == KeyCode::Space && !event.repeat {
                                state.jump_queued = true;
                            } else if code == KeyCode::KeyF && !event.repeat {
                                state.grapple_queued = true;
                            } else if code == KeyCode::KeyR && !event.repeat {
                                state.reload_queued = true;
                            } else if code == KeyCode::KeyE && !event.repeat {
                                state.interact_queued = true;
                            } else if code == KeyCode::Backspace && !event.repeat {
                                state.sim.respawn_pilot();
                                state.prev_snap = state.sim.snapshot();
                            } else if code == KeyCode::F5 && !event.repeat {
                                let all = ChangedAssets {
                                    sky_shader: true,
                                    toon_shader: true,
                                    pilot_tuning: true,
                                    weapons_tuning: true,
                                    courtyard_scene: true,
                                };
                                apply_reloads(state, &self.paths, all);
                            }
                            state.keys.insert(code);
                        }
                        ElementState::Released => {
                            state.keys.remove(&code);
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = now.duration_since(state.last_frame).as_secs_f32().min(MAX_FRAME_DT);
                state.last_frame = now;
                if dt > 1e-4 {
                    state.fps_smooth = state.fps_smooth * 0.9 + (1.0 / dt) * 0.1;
                }

                let changed = state.watcher.poll();
                if changed.any() {
                    apply_reloads(state, &self.paths, changed);
                }

                state.hit_marker_timer = (state.hit_marker_timer - dt).max(0.0);
                state.kill_marker_timer = (state.kill_marker_timer - dt).max(0.0);

                state.accumulator += dt;
                while state.accumulator >= FIXED_DT {
                    state.prev_snap = state.sim.snapshot();
                    let input = build_pilot_input(state);
                    state.sim.step(input, FIXED_DT);
                    for ev in state.sim.drain_events() {
                        match ev {
                            CombatEvent::DummyDamaged { .. } => {
                                state.hit_marker_timer = 0.14;
                            }
                            CombatEvent::DummyDestroyed { .. } => {
                                state.kill_marker_timer = 0.35;
                                state.toast =
                                    Some(("TARGET DESTROYED".to_string(), Instant::now()));
                            }
                            CombatEvent::WeaponPickedUp { equipped, .. } => {
                                let name = state.sim.weapon_spec(equipped).display_name.clone();
                                state.toast = Some((format!("PICKED UP {name}"), Instant::now()));
                            }
                            _ => {}
                        }
                    }
                    state.pending_look = (0.0, 0.0);
                    state.jump_queued = false;
                    state.grapple_queued = false;
                    state.reload_queued = false;
                    state.interact_queued = false;
                    state.accumulator -= FIXED_DT;
                }

                let curr = state.sim.snapshot();
                let alpha = (state.accumulator / FIXED_DT).clamp(0.0, 1.0);
                let eye = state.prev_snap.eye_position.lerp(curr.eye_position, alpha);
                let yaw = state.prev_snap.yaw + (curr.yaw - state.prev_snap.yaw) * alpha;
                let base_pitch =
                    state.prev_snap.pitch + (curr.pitch - state.prev_snap.pitch) * alpha;
                let recoil_pitch = state.prev_snap.recoil_pitch_offset
                    + (curr.recoil_pitch_offset - state.prev_snap.recoil_pitch_offset) * alpha;
                let pitch = (base_pitch + recoil_pitch).clamp(-1.54, 1.54);
                let roll = state.prev_snap.roll + (curr.roll - state.prev_snap.roll) * alpha;
                let camera = CameraView {
                    eye,
                    yaw,
                    pitch,
                    roll,
                };
                let view_proj = state.renderer.view_proj_matrix(camera);
                let grapple_hint = if curr.grapple_target.is_some() {
                    None
                } else {
                    state.sim.best_grapple_candidate().map(|a| a.position)
                };
                let nearby_pickup = state.sim.nearby_weapon_pickup();
                let weapon_spec = state.sim.weapon_spec(curr.weapon.kind).clone();
                let time_sec = state.start_time.elapsed().as_secs_f32();
                let move_speed =
                    (curr.velocity.x * curr.velocity.x + curr.velocity.z * curr.velocity.z).sqrt();
                let dummies = state.sim.dummies();
                let pickups = state.sim.dropped_weapons();
                let tracers = state.sim.active_tracers();
                let vm = ViewmodelState {
                    camera,
                    weapon: curr.weapon,
                    spec: &weapon_spec,
                    move_speed,
                    grounded: curr.grounded,
                    time_sec,
                };
                build_combat_visuals(&mut state.dynamic_meshes, &vm, &dummies, &pickups, tracers);
                state.renderer.upload_dynamic_meshes(
                    &state.dynamic_meshes.outlined_verts,
                    &state.dynamic_meshes.outlined_indices,
                    &state.dynamic_meshes.tracer_verts,
                    &state.dynamic_meshes.tracer_indices,
                );

                let toast_text = state.toast.as_ref().and_then(|(msg, at)| {
                    if at.elapsed() < Duration::from_secs(3) {
                        Some(msg.clone())
                    } else {
                        None
                    }
                });
                if toast_text.is_none() {
                    state.toast = None;
                }

                let raw_input = state.egui_state.take_egui_input(&state.window);
                let egui_output = state.egui_ctx.run_ui(raw_input, |ui| {
                    let params = HudParams {
                        snap: curr,
                        weapon_spec: &weapon_spec,
                        nearby_pickup: nearby_pickup.as_ref(),
                        hit_marker: state.hit_marker_timer > 0.0,
                        kill_marker: state.kill_marker_timer > 0.0,
                        fps: state.fps_smooth,
                        cursor_captured: state.cursor_captured,
                        toast: toast_text.as_deref(),
                        view_proj,
                        grapple_hint,
                    };
                    draw_pilot_hud(ui, &params);
                });
                state
                    .egui_state
                    .handle_platform_output(&state.window, egui_output.platform_output.clone());

                let ppp = state.window.scale_factor() as f32;
                match state.renderer.render_frame(
                    camera,
                    time_sec,
                    egui_output,
                    &state.egui_ctx,
                    ppp,
                ) {
                    FrameStatus::Rendered => {
                        state.frames_rendered += 1;
                        if let Some(target) = self.smoke_test_frames
                            && state.frames_rendered >= target
                        {
                            println!(
                                "SMOKE_TEST_OK adapter=\"{}\" frames={}",
                                state.renderer.adapter_label(),
                                state.frames_rendered
                            );
                            event_loop.exit();
                        }
                    }
                    FrameStatus::Reconfigure => {
                        let size = state.window.inner_size();
                        state.renderer.resize(size.width, size.height);
                    }
                    FrameStatus::Skipped => {}
                }
            }
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        if state.cursor_captured
            && let DeviceEvent::MouseMotion { delta: (dx, dy) } = event
        {
            state.pending_look.0 += dx as f32;
            state.pending_look.1 += dy as f32;
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(state) = &self.state {
            state.window.request_redraw();
        }
    }
}

fn build_pilot_input(state: &AppState) -> PilotInput {
    let mut move_forward = 0.0;
    let mut move_right = 0.0;
    if state.keys.contains(&KeyCode::KeyW) {
        move_forward += 1.0;
    }
    if state.keys.contains(&KeyCode::KeyS) {
        move_forward -= 1.0;
    }
    if state.keys.contains(&KeyCode::KeyD) {
        move_right += 1.0;
    }
    if state.keys.contains(&KeyCode::KeyA) {
        move_right -= 1.0;
    }
    PilotInput {
        move_forward,
        move_right,
        sprint: state.keys.contains(&KeyCode::ShiftLeft)
            || state.keys.contains(&KeyCode::ShiftRight),
        jump: state.jump_queued,
        crouch: state.keys.contains(&KeyCode::ControlLeft)
            || state.keys.contains(&KeyCode::ControlRight)
            || state.keys.contains(&KeyCode::KeyC),
        grapple: state.grapple_queued,
        fire: state.fire_held && state.cursor_captured,
        reload: state.reload_queued,
        interact: state.interact_queued,
        look_delta_x: state.pending_look.0,
        look_delta_y: state.pending_look.1,
    }
}

fn set_cursor_capture(window: &Window, captured: &mut bool, want: bool) {
    if want {
        let locked = window
            .set_cursor_grab(CursorGrabMode::Locked)
            .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined));
        if locked.is_ok() {
            window.set_cursor_visible(false);
            *captured = true;
        }
    } else {
        let _ = window.set_cursor_grab(CursorGrabMode::None);
        window.set_cursor_visible(true);
        *captured = false;
    }
}

fn apply_reloads(state: &mut AppState, paths: &AssetPaths, changed: ChangedAssets) {
    let mut reloaded = Vec::new();
    let mut succeeded = ChangedAssets::default();
    let mut errors = Vec::new();

    if changed.sky_shader {
        match state.renderer.reload_sky_shader(&paths.sky_shader) {
            Ok(()) => {
                succeeded.sky_shader = true;
                reloaded.push("sky_crown.wgsl");
            }
            Err(e) => errors.push(e),
        }
    }
    if changed.toon_shader {
        match state.renderer.reload_toon_shader(&paths.toon_shader) {
            Ok(()) => {
                succeeded.toon_shader = true;
                reloaded.push("toon_outline.wgsl");
            }
            Err(e) => errors.push(e),
        }
    }
    if changed.pilot_tuning {
        match PilotTuning::load_ron(&paths.pilot_tuning) {
            Ok(tuning) => {
                state.sim.update_tuning(tuning);
                succeeded.pilot_tuning = true;
                reloaded.push("pilot.ron");
            }
            Err(e) => errors.push(e.to_string()),
        }
    }
    if changed.weapons_tuning {
        match WeaponCatalog::load_ron(&paths.weapons_tuning) {
            Ok(weapons) => {
                state.sim.update_weapons(weapons);
                succeeded.weapons_tuning = true;
                reloaded.push("weapons.ron");
            }
            Err(e) => errors.push(e.to_string()),
        }
    }
    if changed.courtyard_scene {
        match SectorScene::load_glb(&paths.courtyard_scene) {
            Ok(scene) => {
                state.renderer.upload_scene(&scene);
                state.sim.reload_scene(&scene);
                succeeded.courtyard_scene = true;
                reloaded.push("colonial_courtyard.glb");
            }
            Err(e) => errors.push(e.to_string()),
        }
    }
    state.watcher.mark_reloaded(&succeeded);

    for err in &errors {
        eprintln!("[live-reload error] {err}");
    }
    let msg = if !errors.is_empty() {
        format!("Reload warning: {}", errors[0])
    } else if !reloaded.is_empty() {
        format!("Reloaded {}", reloaded.join(", "))
    } else {
        return;
    };
    state.toast = Some((msg, Instant::now()));
}

struct HudParams<'a> {
    snap: PilotSnapshot,
    weapon_spec: &'a WeaponSpec,
    nearby_pickup: Option<&'a DroppedWeaponSnapshot>,
    hit_marker: bool,
    kill_marker: bool,
    fps: f32,
    cursor_captured: bool,
    toast: Option<&'a str>,
    view_proj: Mat4,
    grapple_hint: Option<Vec3>,
}

fn project_world_to_screen(view_proj: Mat4, world: Vec3, rect: egui::Rect) -> Option<egui::Pos2> {
    let clip = view_proj * Vec4::new(world.x, world.y, world.z, 1.0);
    if clip.w <= 0.1 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    if ndc.z < 0.0 || ndc.z > 1.0 {
        return None;
    }
    let sx = rect.left() + (ndc.x * 0.5 + 0.5) * rect.width();
    let sy = rect.top() + (1.0 - (ndc.y * 0.5 + 0.5)) * rect.height();
    Some(egui::pos2(sx, sy))
}

fn draw_pilot_hud(ui: &mut egui::Ui, params: &HudParams<'_>) {
    let ctx = ui.ctx().clone();
    let snap = params.snap;
    let speed = (snap.velocity.x * snap.velocity.x + snap.velocity.z * snap.velocity.z).sqrt();
    let heading_deg = (-snap.yaw.to_degrees()).rem_euclid(360.0);
    let cardinal = match ((heading_deg + 22.5) / 45.0) as u32 % 8 {
        0 => "N",
        1 => "NE",
        2 => "E",
        3 => "SE",
        4 => "S",
        5 => "SW",
        6 => "W",
        _ => "NW",
    };

    let state_label = match snap.traversal {
        TraversalState::Grounded if snap.sprinting => "SPRINT",
        TraversalState::Grounded => "GROUND",
        TraversalState::Sliding => "SLIDE",
        TraversalState::WallRunning { .. } => "WALL-RUN",
        TraversalState::Mantling => "MANTLE",
        TraversalState::Grappling { .. } => "GRAPPLE",
        TraversalState::Airborne => "AIR",
    };

    // Minimal Pilot crosshair + projected grapple reticle/tether.
    let rect = ctx.content_rect();
    let center = rect.center();
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("crosshair"),
    ));
    let stroke = egui::Stroke::new(1.6, egui::Color32::from_rgba_unmultiplied(245, 224, 178, 220));
    painter.line_segment([center + egui::vec2(-8.0, 0.0), center + egui::vec2(-3.0, 0.0)], stroke);
    painter.line_segment([center + egui::vec2(3.0, 0.0), center + egui::vec2(8.0, 0.0)], stroke);
    painter.line_segment([center + egui::vec2(0.0, -8.0), center + egui::vec2(0.0, -3.0)], stroke);
    painter.line_segment([center + egui::vec2(0.0, 3.0), center + egui::vec2(0.0, 8.0)], stroke);
    if params.hit_marker || params.kill_marker {
        let hm_col = if params.kill_marker {
            egui::Color32::from_rgb(245, 72, 62)
        } else {
            egui::Color32::from_rgb(255, 240, 200)
        };
        let hm = egui::Stroke::new(2.0, hm_col);
        for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            painter.line_segment(
                [
                    center + egui::vec2(dx * 5.0, dy * 5.0),
                    center + egui::vec2(dx * 11.0, dy * 11.0),
                ],
                hm,
            );
        }
    }

    let amber = egui::Color32::from_rgb(245, 198, 92);
    if let Some(target) = snap.grapple_target {
        if let Some(screen) = project_world_to_screen(params.view_proj, target, rect) {
            let wrist = egui::pos2(rect.right() - 120.0, rect.bottom() - 40.0);
            painter.line_segment([wrist, screen], egui::Stroke::new(2.6, amber));
            painter.circle_filled(screen, 5.0, amber);
        }
    } else if let Some(hint) = params.grapple_hint
        && let Some(screen) = project_world_to_screen(params.view_proj, hint, rect)
    {
        let r = 10.0;
        let pts = vec![
            screen + egui::vec2(0.0, -r),
            screen + egui::vec2(r, 0.0),
            screen + egui::vec2(0.0, r),
            screen + egui::vec2(-r, 0.0),
        ];
        painter.add(egui::Shape::closed_line(pts, egui::Stroke::new(1.8, amber)));
        painter.text(
            screen + egui::vec2(0.0, 14.0),
            egui::Align2::CENTER_TOP,
            "[F/RMB] GRAPPLE",
            egui::FontId::proportional(11.0),
            amber,
        );
    }

    // Top-center compass readout.
    egui::Area::new(egui::Id::unique("compass"))
        .anchor(egui::Align2::CENTER_TOP, [0.0, 14.0])
        .show(&ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(20, 18, 24, 165))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(12, 4))
                .show(ui, |ui| {
                    ui.colored_label(
                        egui::Color32::from_rgb(240, 212, 148),
                        format!("HEADING {heading_deg:03.0}° {cardinal}   ·   CROWN RING NORTH"),
                    );
                });
        });

    // Top-left Pilot telemetry.
    egui::Area::new(egui::Id::unique("telemetry"))
        .anchor(egui::Align2::LEFT_TOP, [14.0, 14.0])
        .show(&ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(20, 18, 24, 165))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.colored_label(
                        egui::Color32::from_rgb(245, 224, 178),
                        egui::RichText::new("PILOT // COLONIAL COURTYARD").strong(),
                    );
                    ui.label(format!(
                        "SPD {:4.1} m/s  |  {}  |  {:4.0} FPS",
                        speed, state_label, params.fps
                    ));
                    ui.label(format!(
                        "DBL-JMP {}  |  SLIDE {}",
                        if snap.double_jump_available {
                            "READY"
                        } else {
                            "SPENT"
                        },
                        if snap.slide_ready { "READY" } else { "CD" }
                    ));
                    ui.label(format!(
                        "POS ({:+.1}, {:+.1}, {:+.1})",
                        snap.position.x, snap.position.y, snap.position.z
                    ));
                });
        });

    // Bottom-right Weapon & Ammo card.
    egui::Area::new(egui::Id::unique("weapon_hud"))
        .anchor(egui::Align2::RIGHT_BOTTOM, [-14.0, -14.0])
        .show(&ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(20, 18, 24, 185))
                .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(176, 140, 74)))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.colored_label(
                        egui::Color32::from_rgb(245, 224, 178),
                        egui::RichText::new(&params.weapon_spec.display_name).strong(),
                    );
                    let ammo_color = if snap.weapon.ammo_in_mag == 0 {
                        egui::Color32::from_rgb(242, 88, 74)
                    } else {
                        egui::Color32::from_rgb(252, 246, 232)
                    };
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            ammo_color,
                            egui::RichText::new(format!("{:02}", snap.weapon.ammo_in_mag))
                                .size(22.0)
                                .strong(),
                        );
                        ui.label(
                            egui::RichText::new(format!("/ {:03}", snap.weapon.reserve_ammo))
                                .size(15.0)
                                .color(egui::Color32::from_rgb(198, 192, 178)),
                        );
                    });
                    if snap.weapon.reload_remaining > 0.0 {
                        let dur = params.weapon_spec.reload_duration.max(0.01);
                        let progress = (1.0 - snap.weapon.reload_remaining / dur).clamp(0.0, 1.0);
                        ui.add(
                            egui::ProgressBar::new(progress)
                                .desired_width(140.0)
                                .text("RELOADING"),
                        );
                    }
                });
        });

    if let Some(pickup) = params.nearby_pickup {
        egui::Area::new(egui::Id::unique("pickup_prompt"))
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -86.0])
            .show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgba_unmultiplied(28, 22, 18, 215))
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(232, 190, 104)))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.colored_label(
                            egui::Color32::from_rgb(252, 232, 180),
                            format!(
                                "[E] SWAP FOR {} ({}/{})",
                                pickup.display_name, pickup.ammo_in_mag, pickup.reserve_ammo
                            ),
                        );
                    });
            });
    }

    // Bottom-left compact control hint.
    egui::Area::new(egui::Id::unique("controls"))
        .anchor(egui::Align2::LEFT_BOTTOM, [14.0, -14.0])
        .show(&ctx, |ui| {
            let prompt = if params.cursor_captured {
                "WASD Move  ·  LMB Fire  ·  R Reload  ·  E Swap  ·  Space Jump/Kick  ·  Ctrl/C Slide  ·  F/RMB Grapple  ·  Backspace Respawn  ·  Esc Cursor  ·  F5 Assets"
            } else {
                "Click to lock  ·  LMB Fire  ·  R Reload  ·  E Swap  ·  Space Jump  ·  Ctrl/C Slide  ·  F/RMB Grapple  ·  Backspace Respawn  ·  F5 Assets"
            };
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(20, 18, 24, 150))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(10, 5))
                .show(ui, |ui| {
                    ui.colored_label(egui::Color32::from_rgb(218, 212, 198), prompt);
                });
        });

    if let Some(msg) = params.toast {
        egui::Area::new(egui::Id::unique("toast"))
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -48.0])
            .show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgba_unmultiplied(36, 28, 20, 215))
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(228, 186, 102)))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(14, 6))
                    .show(ui, |ui| {
                        ui.colored_label(egui::Color32::from_rgb(252, 232, 180), msg);
                    });
            });
    }
}

fn parse_smoke_test_frames() -> Option<u64> {
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--smoke-test-frames"
            && let Some(val) = args.next()
        {
            return val.parse::<u64>().ok();
        }
    }
    None
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke_test_frames = parse_smoke_test_frames();
    let paths = AssetPaths::resolve();
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = App::new(paths, smoke_test_frames);
    event_loop.run_app(&mut app)?;

    if let Some(err) = app.init_error {
        return Err(err.into());
    }
    Ok(())
}
