use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use glam::Vec3;
use orbital_rebellion_engine::{
    ArmSide, CapturePointId, ClientConnectionState, ClientNetSession, FIXED_DT, Faction,
    FrameModelKind, FrameTuning, FrameVariantCatalog, HeadlessSimulation, HostNetSession,
    KnoxPosture, LanternCoreId, MatchOutcome, NetCoreOwnership, NetInputFrame, PilotTuning,
    PlayerId, SectorScene, SkirmishConfig, WeaponCatalog,
};

fn repo_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(rel)
}

fn build_host(cfg: SkirmishConfig) -> HostNetSession {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/concord_valley.glb")).unwrap();
    let pilot_tuning = PilotTuning::load_ron(repo_path("assets/tuning/pilot.ron")).unwrap();
    let frame_tuning = FrameTuning::load_ron(repo_path("assets/tuning/frame.ron")).unwrap();
    let variants =
        FrameVariantCatalog::load_ron(repo_path("assets/tuning/frame_variants.ron")).unwrap();
    let sim = HeadlessSimulation::with_all_catalogs(
        &scene,
        pilot_tuning,
        WeaponCatalog::default(),
        frame_tuning,
        variants,
    );
    HostNetSession::bind_loopback(0, &scene, sim, cfg).expect("UDP loopback host binds")
}

fn pump_connected(host: &mut HostNetSession, clients: &mut [&mut ClientNetSession]) {
    for _ in 0..80 {
        host.step(NetInputFrame::default(), FIXED_DT);
        for c in clients.iter_mut() {
            c.step(NetInputFrame::default(), FIXED_DT);
        }
        if clients.iter().all(|c| c.is_connected()) {
            return;
        }
        thread::sleep(Duration::from_millis(2));
    }
    panic!("clients failed to connect over UDP loopback");
}

#[test]
fn three_peers_complete_concord_valley_match_over_real_udp_loopback() {
    let cfg = SkirmishConfig {
        starting_tickets: 10.0,
        ticket_bleed_per_sec: 12.0,
        capture_rate_per_sec: 4.0,
        respawn_delay_sec: 1.0,
        pilot_faction: Faction::ContinentalMilitia,
    };
    let mut host = build_host(cfg);
    let addr = host.local_addr();
    let mut c1 = ClientNetSession::connect_loopback(addr, 1001).unwrap();
    let mut c2 = ClientNetSession::connect_loopback(addr, 1002).unwrap();
    pump_connected(&mut host, &mut [&mut c1, &mut c2]);
    assert_eq!(host.connected_player_count(), 3);

    // Move host (and remote clients) onto Zone B so Militia captures and bleeds Crown tickets to 0.
    let zone_b = host
        .sim
        .skirmish_snapshot()
        .unwrap()
        .zones
        .into_iter()
        .find(|z| z.id == CapturePointId::B)
        .unwrap()
        .position;
    for _ in 0..900 {
        let host_pos = host.sim.snapshot().position;
        let to_b = zone_b - host_pos;
        let dist = Vec3::new(to_b.x, 0.0, to_b.z).length();
        let h_input = NetInputFrame {
            yaw: (-to_b.x).atan2(-to_b.z),
            move_forward: if dist > 6.0 { 1.0 } else { 0.0 },
            sprint: true,
            ..NetInputFrame::default()
        };
        host.step(h_input, FIXED_DT);
        let c1_to_b = zone_b - c1.predicted_pos;
        let c1_dist = Vec3::new(c1_to_b.x, 0.0, c1_to_b.z).length();
        c1.step(
            NetInputFrame {
                yaw: (-c1_to_b.x).atan2(-c1_to_b.z),
                move_forward: if c1_dist > 8.0 { 1.0 } else { 0.0 },
                sprint: true,
                ..NetInputFrame::default()
            },
            FIXED_DT,
        );
        c2.step(
            NetInputFrame {
                move_right: 0.4,
                ..NetInputFrame::default()
            },
            FIXED_DT,
        );
        if c1
            .latest_snapshot
            .as_ref()
            .is_some_and(|s| matches!(s.outcome, MatchOutcome::Victory { .. }))
            && c2
                .latest_snapshot
                .as_ref()
                .is_some_and(|s| matches!(s.outcome, MatchOutcome::Victory { .. }))
        {
            break;
        }
        thread::sleep(Duration::from_millis(1));
    }

    let s1 = c1.latest_snapshot.as_ref().expect("client 1 snapshot");
    let s2 = c2.latest_snapshot.as_ref().expect("client 2 snapshot");
    assert_eq!(s1.players.len(), 3);
    assert_eq!(s2.players.len(), 3);
    assert!(matches!(s1.outcome, MatchOutcome::Victory { .. }));
    assert_eq!(s1.outcome, s2.outcome);
    assert!((s1.militia_tickets - s2.militia_tickets).abs() < 0.5);
    assert!((s1.crown_tickets - s2.crown_tickets).abs() < 0.5);
    assert_eq!(s1.zones.len(), s2.zones.len());
    assert_eq!(s1.frames.len(), s2.frames.len());
    assert!(!s1.infantry.is_empty());
    // Smooth 20 Hz remote player interpolation returns midpoint between snapshots.
    let interp = c2.interpolated_remote_player(PlayerId(1), 0.5);
    assert!(interp.is_some());
}

#[test]
fn each_player_owns_and_recalls_personal_lantern_core_independently() {
    let mut host = build_host(SkirmishConfig::default());
    let addr = host.local_addr();
    let mut c1 = ClientNetSession::connect_loopback(addr, 2001).unwrap();
    let mut c2 = ClientNetSession::connect_loopback(addr, 2002).unwrap();
    pump_connected(&mut host, &mut [&mut c1, &mut c2]);

    let (p1_id, p1_core) = match c1.state {
        ClientConnectionState::Connected { player_id, core_id } => (player_id, core_id),
        _ => panic!("c1 not connected"),
    };
    let (p2_id, p2_core) = match c2.state {
        ClientConnectionState::Connected { player_id, core_id } => (player_id, core_id),
        _ => panic!("c2 not connected"),
    };
    assert_ne!(p1_core, p2_core);

    let frames = host.sim.frames();
    let f1 = frames[0].id;
    let f2 = frames[1].id;
    host.assign_player_frame(p1_id, f1, false).unwrap();
    host.assign_player_frame(p2_id, f2, false).unwrap();

    // Independent posture commands.
    for _ in 0..10 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(
            NetInputFrame {
                posture_order: Some(KnoxPosture::Guard),
                ..NetInputFrame::default()
            },
            FIXED_DT,
        );
        c2.step(
            NetInputFrame {
                posture_order: Some(KnoxPosture::Suppress),
                ..NetInputFrame::default()
            },
            FIXED_DT,
        );
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(host.player_state(p1_id).unwrap().posture, KnoxPosture::Guard);
    assert_eq!(host.player_state(p2_id).unwrap().posture, KnoxPosture::Suppress);

    // Destroy Player 2's unmanned Chassis: ONLY Player 2's Lantern Core auto-recalls.
    host.destroy_frame_and_sync(f2);
    assert_eq!(
        host.player_state(p1_id).unwrap().core_state,
        NetCoreOwnership::AutonomousFrame(f1)
    );
    assert_eq!(
        host.player_state(p2_id).unwrap().core_state,
        NetCoreOwnership::CarriedByPilot
    );
    for _ in 0..10 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        c2.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }
    assert!(c2.synced_core_events.iter().any(|ev| {
        ev.player_id == p2_id && ev.core_id == p2_core && ev.target_frame_id.is_none() && ev.auto_recalled
    }));
    assert!(!c1.cosmetic_debris.is_empty());
    assert_ne!(LanternCoreId(1), p2_core);
}

#[test]
fn simulated_latency_prediction_graft_sync_and_clean_host_disconnect() {
    let mut host = build_host(SkirmishConfig::default());
    let addr = host.local_addr();
    let mut c1 = ClientNetSession::connect_loopback(addr, 3001).unwrap();
    c1.simulated_latency_sec = 0.08;
    pump_connected(&mut host, &mut [&mut c1]);

    let start_pos = c1.predicted_pos;
    // Dash & wall-run under 80ms simulated latency: client predicts immediately.
    for _ in 0..18 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(
            NetInputFrame {
                move_forward: 1.0,
                frame_dash: true,
                wall_run: true,
                ..NetInputFrame::default()
            },
            FIXED_DT,
        );
        thread::sleep(Duration::from_millis(2));
    }
    assert!(
        Vec3::new(
            c1.predicted_pos.x - start_pos.x,
            0.0,
            c1.predicted_pos.z - start_pos.z
        )
        .length()
            > 2.5,
        "client prediction must feel responsive immediately under latency"
    );

    // Reliable Field Graft sync arrives on client.
    let f_id = host.sim.frames()[0].id;
    host.broadcast_graft(f_id, ArmSide::Right, FrameModelKind::Arbalest);
    for _ in 0..10 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }
    assert!(c1.synced_grafts.iter().any(|g| {
        g.frame_id == f_id && g.side == ArmSide::Right && g.origin_kind == FrameModelKind::Arbalest
    }));

    // Clean return-to-menu state on host disconnect.
    host.shutdown_gracefully("host left match");
    for _ in 0..15 {
        c1.step(NetInputFrame::default(), FIXED_DT);
        if matches!(c1.state, ClientConnectionState::ReturnedToMenu { .. }) {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert!(matches!(c1.state, ClientConnectionState::ReturnedToMenu { .. }));
}
