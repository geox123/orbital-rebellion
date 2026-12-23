use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use glam::Vec3;
use orbital_rebellion_engine::{
    ArmSide, AuthoritativeSnapshotPacket, CROWN_SPAWN_PAD, CapturePointId, ChassisLoadout,
    ChassisPowerState, ClientConnectionState, ClientControlMessage, ClientNetSession, FIXED_DT,
    FRAME_DROP_COOLDOWN_SEC, FRAME_TICKET_COST, Faction, FrameModelKind, FrameNetState,
    FrameTuning, FrameVariantCatalog, HeadlessSimulation, HostNetSession, KnoxPosture,
    LanternCoreId, LimbSocket, MILITIA_SPAWN_PAD, MatchOutcome, MatchPhase, NetCoreOwnership,
    NetInputFrame, PILOT_MAX_HEALTH, PILOT_RESPAWN_DURATION_SEC, PILOT_TICKET_COST, PilotTuning,
    PlayerId, ReactorKind, SectorScene, SkirmishConfig, SpawnerUnitKind, UnitSpawner,
    WeaponCatalog, faction_spawn_pad,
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
    assert_eq!(host.match_phase(), MatchPhase::StagingLobby);
    host.deploy_match();
    assert_eq!(host.match_phase(), MatchPhase::ActiveMatch);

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
    host.deploy_match();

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
    host.deploy_match();
    for _ in 0..10 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        if c1.match_phase == MatchPhase::ActiveMatch {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(c1.match_phase, MatchPhase::ActiveMatch);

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

#[test]
fn staging_lobby_freezes_tickets_and_sim_time_until_deploy() {
    let cfg = SkirmishConfig {
        starting_tickets: 50.0,
        ticket_bleed_per_sec: 15.0,
        capture_rate_per_sec: 10.0,
        respawn_delay_sec: 1.0,
        pilot_faction: Faction::ContinentalMilitia,
    };
    let mut host = build_host(cfg);
    let addr = host.local_addr();
    let mut c1 = ClientNetSession::connect_loopback(addr, 4001).unwrap();
    pump_connected(&mut host, &mut [&mut c1]);

    let initial_tick = host.sim.snapshot().tick;
    let initial_sk = host.sim.skirmish_snapshot().unwrap();
    assert_eq!(host.match_phase(), MatchPhase::StagingLobby);

    // Step aggressively with movement/orders while still in StagingLobby: nothing may advance.
    let walk_input = NetInputFrame {
        move_forward: 1.0,
        sprint: true,
        ..NetInputFrame::default()
    };
    for _ in 0..90 {
        host.step(walk_input, FIXED_DT);
        c1.step(walk_input, FIXED_DT);
        thread::sleep(Duration::from_millis(1));
    }

    let after_wait_sk = host.sim.skirmish_snapshot().unwrap();
    assert_eq!(host.sim.snapshot().tick, initial_tick);
    assert_eq!(after_wait_sk.militia_tickets, initial_sk.militia_tickets);
    assert_eq!(after_wait_sk.crown_tickets, initial_sk.crown_tickets);
    assert_eq!(c1.match_phase, MatchPhase::StagingLobby);
    assert_eq!(
        c1.latest_snapshot.as_ref().expect("snapshot").phase,
        MatchPhase::StagingLobby
    );

    // Once Host deploys, Concord Valley simulation ticks advance.
    host.deploy_match();
    for _ in 0..10 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(host.match_phase(), MatchPhase::ActiveMatch);
    assert_eq!(c1.match_phase, MatchPhase::ActiveMatch);
    assert!(host.sim.snapshot().tick > initial_tick);
}

#[test]
fn lobby_roster_sync_propagates_identity_faction_selection_and_clamps_prototype() {
    let mut host = build_host(SkirmishConfig::default());
    let addr = host.local_addr();
    let mut c1 = ClientNetSession::connect_loopback(addr, 5001).unwrap();
    let mut c2 = ClientNetSession::connect_loopback(addr, 5002).unwrap();
    c1.configure_identity("Alice\n\t", "key-alice", None);
    c2.configure_identity("Bob", "key-bob", None);
    pump_connected(&mut host, &mut [&mut c1, &mut c2]);

    let p1_id = match c1.state {
        ClientConnectionState::Connected { player_id, .. } => player_id,
        _ => panic!("c1 not connected"),
    };
    let p2_id = match c2.state {
        ClientConnectionState::Connected { player_id, .. } => player_id,
        _ => panic!("c2 not connected"),
    };

    host.set_player_identity(PlayerId(1), "Commander", Some("key-host"), None);
    host.update_player_lobby_selection(
        PlayerId(1),
        Faction::ContinentalMilitia,
        FrameModelKind::Prototype, // must clamp to Minuteman
        true,
    );
    // Client 1 tries requesting Story-exclusive Prototype on Militia -> clamped to Minuteman.
    c1.send_lobby_selection(Faction::ContinentalMilitia, FrameModelKind::Prototype, true);
    // Client 2 switches to Orbital Crown Arbalest and readies up.
    c2.send_lobby_selection(Faction::OrbitalCrown, FrameModelKind::Arbalest, true);

    for _ in 0..25 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        c2.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }

    let host_p = host.player_state(PlayerId(1)).unwrap();
    assert_eq!(host_p.display_name, "Commander");
    assert_eq!(host_p.selected_frame, FrameModelKind::Minuteman);
    assert!(host_p.ready);

    let p1 = host.player_state(p1_id).unwrap();
    assert_eq!(p1.display_name, "Alice");
    assert_eq!(p1.faction, Faction::ContinentalMilitia);
    assert_eq!(p1.selected_frame, FrameModelKind::Minuteman);
    assert!(p1.ready);

    let p2 = host.player_state(p2_id).unwrap();
    assert_eq!(p2.display_name, "Bob");
    assert_eq!(p2.faction, Faction::OrbitalCrown);
    assert_eq!(p2.selected_frame, FrameModelKind::Arbalest);
    assert!(p2.ready);

    // Client-side roster mirrors host state.
    assert_eq!(c1.lobby_roster.len(), 3);
    let c1_sees_p2 = c1.lobby_roster.iter().find(|r| r.player_id == p2_id).unwrap();
    assert_eq!(c1_sees_p2.display_name, "Bob");
    assert_eq!(c1_sees_p2.faction, Faction::OrbitalCrown);
    assert_eq!(c1_sees_p2.selected_frame, FrameModelKind::Arbalest);
    assert!(c1_sees_p2.ready);
}

#[test]
fn deploy_spawns_faction_pads_applies_militia_refit_only_and_skips_crown_refit() {
    let variants =
        FrameVariantCatalog::load_ron(repo_path("assets/tuning/frame_variants.ron")).unwrap();
    let mut custom_loadout = ChassisLoadout::standard(FrameModelKind::IronwallSapper, &variants);
    custom_loadout.reactor = ReactorKind::SalvagedCrownCapacitor; // +15% max_core_armor

    let mut host = build_host(SkirmishConfig::default());
    let addr = host.local_addr();
    let mut c1 = ClientNetSession::connect_loopback(addr, 6001).unwrap();
    let mut c2 = ClientNetSession::connect_loopback(addr, 6002).unwrap();
    c1.configure_identity("SapperOne", "key-sapper", Some(custom_loadout.clone()));
    c2.configure_identity("CrownOne", "key-crown", Some(custom_loadout.clone()));
    pump_connected(&mut host, &mut [&mut c1, &mut c2]);

    let (p1_id, p1_core) = match c1.state {
        ClientConnectionState::Connected { player_id, core_id } => (player_id, core_id),
        _ => panic!("c1 not connected"),
    };
    let (p2_id, p2_core) = match c2.state {
        ClientConnectionState::Connected { player_id, core_id } => (player_id, core_id),
        _ => panic!("c2 not connected"),
    };

    c1.send_lobby_selection(
        Faction::ContinentalMilitia,
        FrameModelKind::IronwallSapper,
        true,
    );
    // Orbital Crown player selects Aegis (even though they sent an IronwallSapper refit).
    c2.send_lobby_selection(Faction::OrbitalCrown, FrameModelKind::Aegis, true);
    for _ in 0..20 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        c2.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }

    host.deploy_match();

    let p1 = host.player_state(p1_id).unwrap();
    let p2 = host.player_state(p2_id).unwrap();
    let host_p = host.player_state(PlayerId(1)).unwrap();

    // Host and p1 are both Militia -> distinct Z offsets near MILITIA_SPAWN_PAD.
    assert!((host_p.position[0] - MILITIA_SPAWN_PAD.x).abs() < 0.1);
    assert!((p1.position[0] - MILITIA_SPAWN_PAD.x).abs() < 0.1);
    assert!((host_p.position[2] - p1.position[2]).abs() > 4.0);
    // p2 is Crown -> spawned at CROWN_SPAWN_PAD.
    assert!((p2.position[0] - CROWN_SPAWN_PAD.x).abs() < 0.1);
    assert!((p2.position[1] - CROWN_SPAWN_PAD.y).abs() < 0.1);

    let frames = host.sim.frames();
    let p1_fid = match p1.core_state {
        NetCoreOwnership::AutonomousFrame(fid) => fid,
        other => panic!("expected starting AutonomousFrame for p1, got {other:?}"),
    };
    let p2_fid = match p2.core_state {
        NetCoreOwnership::AutonomousFrame(fid) => fid,
        other => panic!("expected starting AutonomousFrame for p2, got {other:?}"),
    };
    let f1 = frames.iter().find(|f| f.id == p1_fid).unwrap();
    let f2 = frames.iter().find(|f| f.id == p2_fid).unwrap();

    assert_eq!(f1.kind, FrameModelKind::IronwallSapper);
    assert_eq!(f1.power, ChassisPowerState::Powered { core: p1_core });
    let baseline_sapper_armor = variants.spec(FrameModelKind::IronwallSapper).max_core_armor;
    assert!(
        f1.max_hull > baseline_sapper_armor * 1.10,
        "Militia custom Barn Hangar refit must apply SalvagedCrownCapacitor armor boost"
    );

    assert_eq!(f2.kind, FrameModelKind::Aegis);
    assert_eq!(f2.power, ChassisPowerState::Powered { core: p2_core });
    let baseline_aegis_armor = variants.spec(FrameModelKind::Aegis).max_core_armor;
    assert!(
        (f2.max_hull - baseline_aegis_armor).abs() < 0.01,
        "Orbital Crown Frames must always deploy factory-new"
    );
}

#[test]
fn disconnect_leaves_frame_inert_and_mid_match_rejoin_restores_identity_and_selection() {
    let mut host = build_host(SkirmishConfig::default());
    let addr = host.local_addr();
    let mut c1 = ClientNetSession::connect_loopback(addr, 7001).unwrap();
    let mut c2 = ClientNetSession::connect_loopback(addr, 7002).unwrap();
    c1.configure_identity("VanguardAce", "reconnect-ace-42", None);
    c2.configure_identity("Teammate", "reconnect-tm-99", None);
    pump_connected(&mut host, &mut [&mut c1, &mut c2]);

    let (p1_id, p1_core_orig) = match c1.state {
        ClientConnectionState::Connected { player_id, core_id } => (player_id, core_id),
        _ => panic!("c1 not connected"),
    };
    c1.send_lobby_selection(Faction::OrbitalCrown, FrameModelKind::Spectre, true);
    for _ in 0..20 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        c2.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }

    host.deploy_match();
    let p1_fid = match host.player_state(p1_id).unwrap().core_state {
        NetCoreOwnership::AutonomousFrame(fid) => fid,
        other => panic!("expected starting frame for p1, got {other:?}"),
    };
    // Put c1 physically inside their Chassis so disconnect must also clear occupied_by_pilot.
    host.assign_player_frame(p1_id, p1_fid, true).unwrap();
    assert!(
        host.sim
            .frames()
            .into_iter()
            .find(|f| f.id == p1_fid)
            .unwrap()
            .occupied_by_pilot
    );

    // Disconnect c1 mid-match (transmitting disconnect packet immediately over UDP).
    c1.disconnect();
    drop(c1);
    for _ in 0..40 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c2.step(NetInputFrame::default(), FIXED_DT);
        if host.player_state(p1_id).is_none() {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert!(host.player_state(p1_id).is_none());
    let abandoned = host
        .sim
        .frames()
        .into_iter()
        .find(|f| f.id == p1_fid)
        .unwrap();
    assert!(!abandoned.occupied_by_pilot, "disconnected pilot must release occupancy");
    assert_eq!(
        abandoned.power,
        ChassisPowerState::Inert,
        "disconnected pilot's Lantern Core must be recalled, leaving Chassis Inert"
    );

    // Rejoin mid-match using the same reconnect_key (even with a different default display name).
    let mut c1_rejoin = ClientNetSession::connect_loopback(addr, 7003).unwrap();
    c1_rejoin.configure_identity("TempName", "reconnect-ace-42", None);
    pump_connected(&mut host, &mut [&mut c1_rejoin, &mut c2]);
    for _ in 0..30 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1_rejoin.step(NetInputFrame::default(), FIXED_DT);
        c2.step(NetInputFrame::default(), FIXED_DT);
        if c1_rejoin.match_phase == MatchPhase::ActiveMatch
            && c1_rejoin.lobby_roster.iter().any(|r| r.display_name == "VanguardAce")
        {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }

    let (rejoin_pid, rejoin_core) = match c1_rejoin.state {
        ClientConnectionState::Connected { player_id, core_id } => (player_id, core_id),
        _ => panic!("rejoined client not connected"),
    };
    let rp = host.player_state(rejoin_pid).unwrap();
    assert_eq!(rp.display_name, "VanguardAce");
    assert_eq!(rp.faction, Faction::OrbitalCrown);
    assert_eq!(rp.selected_frame, FrameModelKind::Spectre);
    assert_ne!(rejoin_core, LanternCoreId(1));
    assert_ne!(rejoin_core, p1_core_orig);
    assert!((rp.position[0] - CROWN_SPAWN_PAD.x).abs() < 0.1);
    assert_eq!(c1_rejoin.match_phase, MatchPhase::ActiveMatch);

    let new_fid = match rp.core_state {
        NetCoreOwnership::AutonomousFrame(fid) => fid,
        other => panic!("rejoined player must deploy beside a fresh Chassis, got {other:?}"),
    };
    let new_frame = host
        .sim
        .frames()
        .into_iter()
        .find(|f| f.id == new_fid)
        .unwrap();
    assert_eq!(new_frame.kind, FrameModelKind::Spectre);
    assert_eq!(new_frame.power, ChassisPowerState::Powered { core: rejoin_core });
}

#[test]
fn another_pilot_can_claim_abandoned_inert_chassis_after_disconnect() {
    let mut host = build_host(SkirmishConfig::default());
    let addr = host.local_addr();
    let mut c1 = ClientNetSession::connect_loopback(addr, 8001).unwrap();
    pump_connected(&mut host, &mut [&mut c1]);

    let p1_id = match c1.state {
        ClientConnectionState::Connected { player_id, .. } => player_id,
        _ => panic!("c1 not connected"),
    };
    host.deploy_match();
    let p1_fid = match host.player_state(p1_id).unwrap().core_state {
        NetCoreOwnership::AutonomousFrame(fid) => fid,
        other => panic!("expected starting frame for p1, got {other:?}"),
    };
    c1.disconnect();
    drop(c1);
    for _ in 0..40 {
        host.step(NetInputFrame::default(), FIXED_DT);
        if host.player_state(p1_id).is_none() {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert!(host.player_state(p1_id).is_none());

    // Place the abandoned Inert Chassis directly beside Host (Player 1) and interact.
    let host_pos = Vec3::from_array(host.player_state(PlayerId(1)).unwrap().position);
    host.sim.set_frame_pose(p1_fid, host_pos + Vec3::new(1.5, 0.0, 0.0), 0.0);
    let mut host_claimed = false;
    for _ in 0..5 {
        host.step(
            NetInputFrame {
                interact_frame: true,
                ..NetInputFrame::default()
            },
            FIXED_DT,
        );
        if matches!(
            host.player_state(PlayerId(1)).unwrap().core_state,
            NetCoreOwnership::PilotedFrame(fid) if fid == p1_fid
        ) {
            host_claimed = true;
            break;
        }
    }
    assert!(host_claimed, "host must be able to claim abandoned Inert Chassis");
    let claimed = host
        .sim
        .frames()
        .into_iter()
        .find(|f| f.id == p1_fid)
        .unwrap();
    assert!(claimed.occupied_by_pilot);
    assert_eq!(
        claimed.power,
        ChassisPowerState::Powered {
            core: LanternCoreId(1)
        }
    );
}

#[test]
fn lobby_selection_ignored_outside_staging_and_deploy_ignored_in_match_ended() {
    let cfg = SkirmishConfig {
        starting_tickets: 2.0,
        ticket_bleed_per_sec: 50.0,
        capture_rate_per_sec: 20.0,
        respawn_delay_sec: 1.0,
        pilot_faction: Faction::ContinentalMilitia,
    };
    let mut host = build_host(cfg);
    let addr = host.local_addr();
    let mut c1 = ClientNetSession::connect_loopback(addr, 8101).unwrap();
    pump_connected(&mut host, &mut [&mut c1]);

    let p1_id = match c1.state {
        ClientConnectionState::Connected { player_id, .. } => player_id,
        _ => panic!("c1 not connected"),
    };
    host.deploy_match();
    let frame_count_at_deploy = host.sim.frames().len();
    let orig_faction = host.player_state(p1_id).unwrap().faction;
    let orig_frame = host.player_state(p1_id).unwrap().selected_frame;

    // Attempt selection change during ActiveMatch -> must be ignored.
    c1.send_lobby_selection(Faction::OrbitalCrown, FrameModelKind::Spectre, false);
    for _ in 0..15 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(host.player_state(p1_id).unwrap().faction, orig_faction);
    assert_eq!(host.player_state(p1_id).unwrap().selected_frame, orig_frame);

    // Move host to Zone B to finish match -> MatchEnded.
    let zone_b = host
        .sim
        .skirmish_snapshot()
        .unwrap()
        .zones
        .into_iter()
        .find(|z| z.id == CapturePointId::B)
        .unwrap()
        .position;
    for _ in 0..600 {
        let host_pos = host.sim.snapshot().position;
        let to_b = zone_b - host_pos;
        let dist = Vec3::new(to_b.x, 0.0, to_b.z).length();
        host.step(
            NetInputFrame {
                yaw: (-to_b.x).atan2(-to_b.z),
                move_forward: if dist > 4.0 { 1.0 } else { 0.0 },
                sprint: true,
                ..NetInputFrame::default()
            },
            FIXED_DT,
        );
        c1.step(NetInputFrame::default(), FIXED_DT);
        if host.match_phase() == MatchPhase::MatchEnded {
            break;
        }
    }
    assert_eq!(host.match_phase(), MatchPhase::MatchEnded);

    // deploy_match() and selection changes must both be ignored in MatchEnded.
    host.deploy_match();
    host.update_player_lobby_selection(p1_id, Faction::OrbitalCrown, FrameModelKind::Aegis, false);
    c1.send_lobby_selection(Faction::OrbitalCrown, FrameModelKind::Aegis, false);
    for _ in 0..15 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(host.match_phase(), MatchPhase::MatchEnded);
    assert_eq!(host.sim.frames().len(), frame_count_at_deploy);
    assert_eq!(host.player_state(p1_id).unwrap().faction, orig_faction);
    assert_eq!(host.player_state(p1_id).unwrap().selected_frame, orig_frame);
}

#[test]
fn duplicate_lobby_hello_and_active_reconnect_key_impersonation_rejected() {
    let mut host = build_host(SkirmishConfig::default());
    let addr = host.local_addr();
    host.set_player_identity(PlayerId(1), "RealHost", Some("host-secret-key"), None);
    let mut c1 = ClientNetSession::connect_loopback(addr, 8201).unwrap();
    let mut c2 = ClientNetSession::connect_loopback(addr, 8202).unwrap();
    c1.configure_identity("Alice", "alice-key", None);
    c2.configure_identity("ImpostorHost", "host-secret-key", None);
    pump_connected(&mut host, &mut [&mut c1, &mut c2]);

    let p1_id = match c1.state {
        ClientConnectionState::Connected { player_id, .. } => player_id,
        _ => panic!("c1 not connected"),
    };
    let p2_id = match c2.state {
        ClientConnectionState::Connected { player_id, .. } => player_id,
        _ => panic!("c2 not connected"),
    };
    for _ in 0..20 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        c2.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }

    // c2 tried to claim Host's active key: must NOT impersonate Host or alter Host's entry.
    assert_eq!(host.player_state(PlayerId(1)).unwrap().display_name, "RealHost");
    assert_eq!(host.player_state(p1_id).unwrap().display_name, "Alice");
    assert_eq!(host.player_state(p2_id).unwrap().display_name, "ImpostorHost");
    assert!(
        host.lobby_roster()
            .iter()
            .find(|r| r.player_id == p1_id)
            .unwrap()
            .hello_received
    );

    // Send a duplicate LobbyHello from c1 trying to hijack another name/key -> ignored.
    let spoof = ClientControlMessage::LobbyHello {
        display_name: "EvilAlice".to_string(),
        reconnect_key: "host-secret-key".to_string(),
        hangar_loadout: None,
    };
    c1.core.client.send_message(
        renet::DefaultChannel::ReliableOrdered,
        serde_json::to_vec(&spoof).unwrap(),
    );
    for _ in 0..15 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        c2.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(host.player_state(p1_id).unwrap().display_name, "Alice");
    assert_eq!(host.player_state(PlayerId(1)).unwrap().display_name, "RealHost");
}

#[test]
fn rejoin_uses_lowest_unused_spawn_slot_without_overlapping_teammate() {
    let mut host = build_host(SkirmishConfig::default());
    let addr = host.local_addr();
    let mut c1 = ClientNetSession::connect_loopback(addr, 8301).unwrap();
    let mut c2 = ClientNetSession::connect_loopback(addr, 8302).unwrap();
    c1.configure_identity("CrownSlot0", "crown-slot-0", None);
    c2.configure_identity("CrownSlot1", "crown-slot-1", None);
    pump_connected(&mut host, &mut [&mut c1, &mut c2]);

    let p1_id = match c1.state {
        ClientConnectionState::Connected { player_id, .. } => player_id,
        _ => panic!("c1 not connected"),
    };
    let p2_id = match c2.state {
        ClientConnectionState::Connected { player_id, .. } => player_id,
        _ => panic!("c2 not connected"),
    };
    c1.send_lobby_selection(Faction::OrbitalCrown, FrameModelKind::Vanguard, true);
    c2.send_lobby_selection(Faction::OrbitalCrown, FrameModelKind::Aegis, true);
    for _ in 0..20 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        c2.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }
    host.deploy_match();
    let p1_orig_pos = host.player_state(p1_id).unwrap().position;
    let p2_orig_pos = host.player_state(p2_id).unwrap().position;
    assert!((p1_orig_pos[2] - faction_spawn_pad(Faction::OrbitalCrown, 0).z).abs() < 0.05);
    assert!((p2_orig_pos[2] - faction_spawn_pad(Faction::OrbitalCrown, 1).z).abs() < 0.05);

    // Slot 0 disconnects while slot 1 stays deployed.
    c1.disconnect();
    drop(c1);
    for _ in 0..40 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c2.step(NetInputFrame::default(), FIXED_DT);
        if host.player_state(p1_id).is_none() {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert!(host.player_state(p1_id).is_none());

    // Rejoining Crown player must reclaim slot 0 (distinct Z from remaining slot-1 teammate).
    let mut c1_rejoin = ClientNetSession::connect_loopback(addr, 8303).unwrap();
    c1_rejoin.configure_identity("Temp", "crown-slot-0", None);
    pump_connected(&mut host, &mut [&mut c1_rejoin, &mut c2]);
    for _ in 0..30 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1_rejoin.step(NetInputFrame::default(), FIXED_DT);
        c2.step(NetInputFrame::default(), FIXED_DT);
        if c1_rejoin.latest_snapshot.as_ref().is_some_and(|s| {
            matches!(c1_rejoin.state, ClientConnectionState::Connected { player_id, .. } if s.players.iter().any(|p| p.player_id == player_id && p.deployed))
        }) {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    let rejoin_pid = match c1_rejoin.state {
        ClientConnectionState::Connected { player_id, .. } => player_id,
        _ => panic!("rejoin client not connected"),
    };
    let rp = host.player_state(rejoin_pid).unwrap();
    assert!(rp.deployed);
    assert!((rp.position[2] - p1_orig_pos[2]).abs() < 0.05);
    assert!(
        (rp.position[2] - p2_orig_pos[2]).abs() > 4.0,
        "rejoiner must not overlap remaining teammate at slot 1"
    );
}

#[test]
fn sync_remote_frame_snapshot_inserts_dynamic_chassis_with_grafts_and_damage() {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/concord_valley.glb")).unwrap();
    let pilot_tuning = PilotTuning::load_ron(repo_path("assets/tuning/pilot.ron")).unwrap();
    let frame_tuning = FrameTuning::load_ron(repo_path("assets/tuning/frame.ron")).unwrap();
    let variants =
        FrameVariantCatalog::load_ron(repo_path("assets/tuning/frame_variants.ron")).unwrap();
    let mut sim = HeadlessSimulation::with_all_catalogs(
        &scene,
        pilot_tuning,
        WeaponCatalog::default(),
        frame_tuning,
        variants,
    );
    let nf = FrameNetState {
        id: 4242,
        kind: FrameModelKind::Spectre,
        position: [12.0, 0.2, -9.0],
        yaw: 1.25,
        power_core: Some(LanternCoreId(7)),
        core_armor: 140.0,
        max_core_armor: 320.0,
        downed: true,
        severed_mask: 1 << (LimbSocket::Head as u8),
        grafted_left_origin: Some(FrameModelKind::Aegis),
        grafted_right_origin: Some(FrameModelKind::Arbalest),
    };
    sim.sync_remote_frame_snapshot(&nf);

    let f = sim.frames().into_iter().find(|f| f.id == 4242).expect("inserted frame");
    assert_eq!(f.kind, FrameModelKind::Spectre);
    assert!((f.position - Vec3::new(12.0, 0.2, -9.0)).length() < 1e-4);
    assert!((f.yaw - 1.25).abs() < 1e-4);
    assert_eq!(
        f.power,
        ChassisPowerState::Powered {
            core: LanternCoreId(7)
        }
    );
    assert!((f.hull - 140.0).abs() < 1e-4);
    assert!((f.max_hull - 320.0).abs() < 1e-4);

    let c = sim
        .frame_combat_snapshots()
        .into_iter()
        .find(|c| c.frame_id == 4242)
        .expect("inserted combat snapshot");
    assert!(c.downed);
    assert!(c.limb(LimbSocket::Head).severed);
    assert!(c.optics_comms_degraded);
    assert_eq!(c.limb(LimbSocket::LeftArm).origin_kind, FrameModelKind::Aegis);
    assert_eq!(
        c.limb(LimbSocket::RightArm).origin_kind,
        FrameModelKind::Arbalest
    );
    assert!(c.has_offhand_shield, "Aegis left arm graft carries offhand shield");
    assert!(
        (c.position - Vec3::new(12.0, 0.2, -9.0)).length() < 1e-4,
        "combat pose must match snapshot"
    );
}

#[test]
fn remote_pilot_and_frame_fire_reload_shield_block_and_graft_dispatch() {
    let mut host = build_host(SkirmishConfig::default());
    let addr = host.local_addr();
    let mut c1 = ClientNetSession::connect_loopback(addr, 9001).unwrap();
    let mut c2 = ClientNetSession::connect_loopback(addr, 9002).unwrap();
    pump_connected(&mut host, &mut [&mut c1, &mut c2]);

    let p1_id = match c1.state {
        ClientConnectionState::Connected { player_id, .. } => player_id,
        _ => panic!("c1 not connected"),
    };
    let p2_id = match c2.state {
        ClientConnectionState::Connected { player_id, .. } => player_id,
        _ => panic!("c2 not connected"),
    };
    c1.send_lobby_selection(Faction::ContinentalMilitia, FrameModelKind::Minuteman, true);
    c2.send_lobby_selection(Faction::OrbitalCrown, FrameModelKind::Aegis, true);
    for _ in 0..20 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        c2.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }
    host.deploy_match();

    // 1. Remote on-foot Pilot fire + reload dispatch.
    let initial_ammo = host.player_weapon_state(p1_id).unwrap().ammo_in_mag;
    for _ in 0..10 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(
            NetInputFrame {
                fire: true,
                ..NetInputFrame::default()
            },
            FIXED_DT,
        );
        c2.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }
    let after_fire_ammo = host.player_weapon_state(p1_id).unwrap().ammo_in_mag;
    assert!(
        after_fire_ammo < initial_ammo,
        "remote on-foot fire must consume magazine ammo ({after_fire_ammo} vs {initial_ammo})"
    );
    // Send reload edge -> reload_remaining becomes > 0.
    let mut reload_started = false;
    for _ in 0..12 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(
            NetInputFrame {
                reload: true,
                ..NetInputFrame::default()
            },
            FIXED_DT,
        );
        c2.step(NetInputFrame::default(), FIXED_DT);
        if host.player_weapon_state(p1_id).unwrap().reload_remaining > 0.0 {
            reload_started = true;
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert!(reload_started, "remote reload input must trigger reload timer");

    // 2. Remote Frame embark + shield_block + fire + graft dispatch.
    let p2_fid = match host.player_state(p2_id).unwrap().core_state {
        NetCoreOwnership::AutonomousFrame(fid) => fid,
        other => panic!("expected starting autonomous frame for p2, got {other:?}"),
    };
    host.assign_player_frame(p2_id, p2_fid, true).unwrap();
    // Move p1's chassis directly in front of p2's Aegis facing West (+X -> -X).
    let p1_fid = match host.player_state(p1_id).unwrap().core_state {
        NetCoreOwnership::AutonomousFrame(fid) => fid,
        other => panic!("expected starting autonomous frame for p1, got {other:?}"),
    };
    let p2_pos = host
        .sim
        .frames()
        .into_iter()
        .find(|f| f.id == p2_fid)
        .unwrap()
        .position;
    let target_pos = p2_pos + Vec3::new(-18.0, 0.0, 0.0);
    host.sim.set_frame_pose(p1_fid, target_pos, -std::f32::consts::FRAC_PI_2);
    let p1_hull_before = host
        .sim
        .frames()
        .into_iter()
        .find(|f| f.id == p1_fid)
        .unwrap()
        .hull;
    // Also damage p2's right arm and drop a salvageable arm beside p2 by downing a dummy frame.
    let donor_fid = host.sim.spawn_frame(
        FrameModelKind::RangerCourier,
        p2_pos + Vec3::new(0.0, 0.0, 3.0),
        0.0,
    );
    host.sim.damage_frame_limb(p2_fid, LimbSocket::RightArm, 40.0);
    host.sim.damage_frame_limb(donor_fid, LimbSocket::Core, 9999.0);
    let _ = host.sim.drain_frame_combat_events();

    let mut saw_shield = false;
    let mut saw_graft_started = false;
    for _ in 0..45 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        c2.step(
            NetInputFrame {
                yaw: std::f32::consts::FRAC_PI_2, // look toward -X where p1's Frame sits
                pitch: 0.0,
                fire: true,
                shield_block: true,
                graft: true,
                ..NetInputFrame::default()
            },
            FIXED_DT,
        );
        if host
            .sim
            .frame_combat_snapshots()
            .into_iter()
            .find(|c| c.frame_id == p2_fid)
            .is_some_and(|c| c.shield_raised)
        {
            saw_shield = true;
        }
        if host
            .sim
            .frame_combat_snapshots()
            .into_iter()
            .find(|c| c.frame_id == p2_fid)
            .is_some_and(|c| c.active_graft.is_some() || c.limb(LimbSocket::RightArm).origin_kind != FrameModelKind::Aegis)
        {
            saw_graft_started = true;
        }
        thread::sleep(Duration::from_millis(1));
    }
    let p1_hull_after = host
        .sim
        .frames()
        .into_iter()
        .find(|f| f.id == p1_fid)
        .unwrap()
        .hull;
    assert!(saw_shield, "remote shield_block must raise Aegis offhand shield");
    assert!(
        saw_graft_started,
        "remote graft hold must begin clamping salvageable severed arm debris"
    );
    assert!(
        p1_hull_after < p1_hull_before,
        "remote opposing-faction Frame fire must damage enemy Frame ({p1_hull_after} vs {p1_hull_before})"
    );
}

#[test]
fn split_faction_zone_capture_and_downed_pilot_adds_no_weight() {
    let mut scene = SectorScene::load_glb(repo_path("assets/scenes/concord_valley.glb")).unwrap();
    // Remove AI bots/Infantry so only human Pilots determine zone control.
    scene.unit_spawners.clear();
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
    let cfg = SkirmishConfig {
        starting_tickets: 200.0,
        ticket_bleed_per_sec: 1.0,
        capture_rate_per_sec: 1.5,
        respawn_delay_sec: PILOT_RESPAWN_DURATION_SEC,
        pilot_faction: Faction::ContinentalMilitia,
    };
    let mut host = HostNetSession::bind_loopback(0, &scene, sim, cfg).unwrap();
    let addr = host.local_addr();
    let mut c1 = ClientNetSession::connect_loopback(addr, 9101).unwrap();
    pump_connected(&mut host, &mut [&mut c1]);

    let p1_id = match c1.state {
        ClientConnectionState::Connected { player_id, .. } => player_id,
        _ => panic!("c1 not connected"),
    };
    c1.send_lobby_selection(Faction::OrbitalCrown, FrameModelKind::Vanguard, true);
    for _ in 0..20 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }
    host.deploy_match();

    let zone_c_snap = host
        .sim
        .skirmish_snapshot()
        .unwrap()
        .zones
        .into_iter()
        .find(|z| z.id == CapturePointId::C)
        .unwrap();
    let zone_c = zone_c_snap.position;
    let zone_c_radius = zone_c_snap.radius;
    let horiz = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();

    // Drive Crown Pilot (c1) into Zone C through HostSessionCore::step (no set_extra_pilots bypass),
    // while parking Militia Host just outside Zone C so Host can walk in right after downing c1.
    let host_wait_pos = zone_c + Vec3::new(-(zone_c_radius + 8.0), 0.0, 0.0);
    for _ in 0..600 {
        let host_pos = Vec3::from_array(host.player_state(PlayerId(1)).unwrap().position);
        let to_wait = host_wait_pos - host_pos;
        let h_input = NetInputFrame {
            yaw: (-to_wait.x).atan2(-to_wait.z),
            move_forward: if horiz(host_pos, host_wait_pos) > 1.5 {
                1.0
            } else {
                0.0
            },
            frame_dash: true,
            ..NetInputFrame::default()
        };
        let c1_pos = Vec3::from_array(host.player_state(p1_id).unwrap().position);
        let to_c = zone_c - c1_pos;
        let c1_input = NetInputFrame {
            yaw: (-to_c.x).atan2(-to_c.z),
            move_forward: if horiz(c1_pos, zone_c) > 2.0 {
                1.0
            } else {
                0.0
            },
            frame_dash: true,
            ..NetInputFrame::default()
        };
        host.step(h_input, FIXED_DT);
        c1.step(c1_input, FIXED_DT);
        let host_arrived = horiz(host_pos, host_wait_pos) <= 2.5;
        let ctrl = host
            .sim
            .skirmish_snapshot()
            .unwrap()
            .zones
            .into_iter()
            .find(|z| z.id == CapturePointId::C)
            .unwrap()
            .control;
        if ctrl < -0.5 && host_arrived {
            break;
        }
        thread::sleep(Duration::from_millis(1));
    }
    let c1_pos_inside = Vec3::from_array(host.player_state(p1_id).unwrap().position);
    assert!(
        horiz(c1_pos_inside, zone_c) <= zone_c_radius,
        "Crown Pilot must be inside Zone C before being downed"
    );
    let ctrl_crown = host
        .sim
        .skirmish_snapshot()
        .unwrap()
        .zones
        .into_iter()
        .find(|z| z.id == CapturePointId::C)
        .unwrap()
        .control;
    assert!(
        ctrl_crown < -0.5,
        "Orbital Crown Pilot must shift zone control negative toward Crown, got {ctrl_crown}"
    );

    // Down the Crown Pilot while STILL inside Zone C -> 0 weight!
    assert!(host.damage_player(p1_id, 999.0, Some(Faction::ContinentalMilitia)));
    assert!(host.player_state(p1_id).unwrap().downed);
    assert!(
        horiz(
            Vec3::from_array(host.player_state(p1_id).unwrap().position),
            zone_c
        ) <= zone_c_radius,
        "downed Crown Pilot must remain physically inside Zone C"
    );

    // Drive Militia Host inside Zone C through HostSessionCore::step while Crown Pilot is still downed inside.
    let mut saw_downed_crown_inside_during_flip = false;
    for _ in 0..180 {
        let host_pos = Vec3::from_array(host.player_state(PlayerId(1)).unwrap().position);
        let to_c = zone_c - host_pos;
        let h_input = NetInputFrame {
            yaw: (-to_c.x).atan2(-to_c.z),
            move_forward: if horiz(host_pos, zone_c) > 2.0 {
                1.0
            } else {
                0.0
            },
            frame_dash: true,
            ..NetInputFrame::default()
        };
        host.step(h_input, FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        let p1_now = host.player_state(p1_id).unwrap();
        let ctrl = host
            .sim
            .skirmish_snapshot()
            .unwrap()
            .zones
            .into_iter()
            .find(|z| z.id == CapturePointId::C)
            .unwrap()
            .control;
        if p1_now.downed
            && horiz(Vec3::from_array(p1_now.position), zone_c) <= zone_c_radius
            && ctrl > ctrl_crown + 0.1
        {
            saw_downed_crown_inside_during_flip = true;
        }
        if ctrl > 0.0 {
            break;
        }
    }
    assert!(
        saw_downed_crown_inside_during_flip,
        "Zone C must swing toward Militia while Crown Pilot is still downed inside Zone C"
    );
    let ctrl_militia = host
        .sim
        .skirmish_snapshot()
        .unwrap()
        .zones
        .into_iter()
        .find(|z| z.id == CapturePointId::C)
        .unwrap()
        .control;
    assert!(
        ctrl_militia > 0.0,
        "Continental Militia Pilot must flip control positive when Crown Pilot is downed inside Zone C, got {ctrl_militia}"
    );
}

#[test]
fn pvp_friendly_fire_blocked_and_ticket_losses_credit_occupying_faction() {
    let cfg = SkirmishConfig {
        starting_tickets: 100.0,
        ticket_bleed_per_sec: 0.0,
        capture_rate_per_sec: 0.0,
        respawn_delay_sec: PILOT_RESPAWN_DURATION_SEC,
        pilot_faction: Faction::ContinentalMilitia,
    };
    let mut host = build_host(cfg);
    let addr = host.local_addr();
    let mut c_ally = ClientNetSession::connect_loopback(addr, 9201).unwrap();
    let mut c_crown = ClientNetSession::connect_loopback(addr, 9202).unwrap();
    pump_connected(&mut host, &mut [&mut c_ally, &mut c_crown]);

    let ally_id = match c_ally.state {
        ClientConnectionState::Connected { player_id, .. } => player_id,
        _ => panic!("ally not connected"),
    };
    let crown_id = match c_crown.state {
        ClientConnectionState::Connected { player_id, .. } => player_id,
        _ => panic!("crown not connected"),
    };
    c_ally.send_lobby_selection(Faction::ContinentalMilitia, FrameModelKind::RangerCourier, true);
    c_crown.send_lobby_selection(Faction::OrbitalCrown, FrameModelKind::Spectre, true);
    for _ in 0..20 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c_ally.step(NetInputFrame::default(), FIXED_DT);
        c_crown.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }
    host.deploy_match();

    let before_sk = host.sim.skirmish_snapshot().unwrap();
    // Friendly fire MUST be blocked (Militia -> Militia).
    assert!(!host.damage_player(ally_id, 50.0, Some(Faction::ContinentalMilitia)));
    assert_eq!(host.player_state(ally_id).unwrap().health, PILOT_MAX_HEALTH);

    // Opposing damage downs Crown Pilot -> deducts PILOT_TICKET_COST (2.0) from Crown ONLY!
    assert!(host.damage_player(crown_id, 150.0, Some(Faction::ContinentalMilitia)));
    assert!(host.player_state(crown_id).unwrap().downed);
    assert!(
        (host.player_state(crown_id).unwrap().respawn_timer_sec - PILOT_RESPAWN_DURATION_SEC).abs()
            < 1e-3
    );
    let after_pilot_down = host.sim.skirmish_snapshot().unwrap();
    assert!(
        (before_sk.crown_tickets - after_pilot_down.crown_tickets - PILOT_TICKET_COST).abs() < 0.01,
        "downed Crown Pilot must deduct {PILOT_TICKET_COST} tickets from Crown"
    );
    assert!(
        (before_sk.militia_tickets - after_pilot_down.militia_tickets).abs() < 0.01,
        "downed Crown Pilot must NOT deduct tickets from Militia host"
    );

    // Destroying Crown's personal Chassis deducts FRAME_TICKET_COST (5.0) from Crown ONLY
    // AND starts Crown's 15.0s replacement cooldown!
    let crown_fid = match host.player_state(crown_id).unwrap().core_state {
        NetCoreOwnership::AutonomousFrame(fid) => fid,
        other => panic!("expected Crown starting frame, got {other:?}"),
    };
    host.destroy_frame_and_sync(crown_fid);
    let after_frame_down = host.sim.skirmish_snapshot().unwrap();
    assert!(
        (after_pilot_down.crown_tickets - after_frame_down.crown_tickets - FRAME_TICKET_COST).abs()
            < 0.01,
        "destroyed Crown Chassis must deduct {FRAME_TICKET_COST} tickets from Crown"
    );
    assert!(
        (after_pilot_down.militia_tickets - after_frame_down.militia_tickets).abs() < 0.01,
        "destroyed Crown Chassis must NOT deduct tickets from Militia host"
    );
    assert!(
        (host.player_state(crown_id).unwrap().frame_drop_cooldown_sec - FRAME_DROP_COOLDOWN_SEC)
            .abs()
            < 1e-3
    );
}

#[test]
fn pad_respawn_and_15s_replacement_chassis_cooldown_auto_spawn() {
    let mut host = build_host(SkirmishConfig::default());
    let addr = host.local_addr();
    let mut c_crown = ClientNetSession::connect_loopback(addr, 9301).unwrap();
    pump_connected(&mut host, &mut [&mut c_crown]);

    let crown_id = match c_crown.state {
        ClientConnectionState::Connected { player_id, .. } => player_id,
        _ => panic!("crown not connected"),
    };
    c_crown.send_lobby_selection(Faction::OrbitalCrown, FrameModelKind::Arbalest, true);
    for _ in 0..20 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c_crown.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }
    host.deploy_match();
    let orig_fid = match host.player_state(crown_id).unwrap().core_state {
        NetCoreOwnership::AutonomousFrame(fid) => fid,
        other => panic!("expected Crown frame, got {other:?}"),
    };
    host.destroy_frame_and_sync(orig_fid);
    assert!(host.damage_player(crown_id, 200.0, Some(Faction::ContinentalMilitia)));

    // Step 4.2s (keeping client alive) -> Pilot respawns on foot at Crown pad with full health,
    // Frame still on cooldown.
    for _ in 0..255 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c_crown.step(NetInputFrame::default(), FIXED_DT);
    }
    let after_4s = host.player_state(crown_id).unwrap();
    assert!(!after_4s.downed);
    assert!((after_4s.health - PILOT_MAX_HEALTH).abs() < 0.01);
    assert!((after_4s.position[0] - CROWN_SPAWN_PAD.x).abs() < 0.1);
    assert!(
        after_4s.frame_drop_cooldown_sec > 9.0,
        "Frame replacement cooldown must still be ticking at ~4.2s"
    );

    // Step another 11.2s (total ~15.4s, keeping client alive) -> fresh replacement Arbalest
    // Chassis spawns beside pad and replicates to the remote client!
    for _ in 0..675 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c_crown.step(NetInputFrame::default(), FIXED_DT);
    }
    let after_15s = host.player_state(crown_id).unwrap();
    assert_eq!(after_15s.frame_drop_cooldown_sec, 0.0);
    let new_fid = match after_15s.core_state {
        NetCoreOwnership::AutonomousFrame(fid) => fid,
        other => panic!("expected auto-spawned replacement Chassis, got {other:?}"),
    };
    assert_ne!(new_fid, orig_fid);
    let new_frame = host
        .sim
        .frames()
        .into_iter()
        .find(|f| f.id == new_fid)
        .expect("replacement frame exists in sim");
    assert_eq!(new_frame.kind, FrameModelKind::Arbalest);
    assert!((new_frame.position.x - CROWN_SPAWN_PAD.x).abs() < 10.0);
    // Remote snapshot must include the newly auto-spawned Chassis.
    assert!(
        c_crown
            .latest_snapshot
            .as_ref()
            .is_some_and(|s| s.frames.iter().any(|f| f.id == new_fid && f.kind == FrameModelKind::Arbalest)),
        "remote client must receive newly auto-spawned replacement Chassis in snapshot"
    );
}

#[test]
fn return_to_lobby_resets_match_and_keeps_connected_players_with_selection() {
    let cfg = SkirmishConfig {
        starting_tickets: 10.0,
        ticket_bleed_per_sec: 20.0,
        capture_rate_per_sec: 10.0,
        respawn_delay_sec: PILOT_RESPAWN_DURATION_SEC,
        pilot_faction: Faction::ContinentalMilitia,
    };
    let mut host = build_host(cfg);
    let addr = host.local_addr();
    let mut c1 = ClientNetSession::connect_loopback(addr, 9401).unwrap();
    c1.configure_identity("RematchAce", "rematch-key-1", None);
    pump_connected(&mut host, &mut [&mut c1]);

    let (p1_id, p1_core) = match c1.state {
        ClientConnectionState::Connected { player_id, core_id } => (player_id, core_id),
        _ => panic!("c1 not connected"),
    };
    c1.send_lobby_selection(Faction::OrbitalCrown, FrameModelKind::Spectre, true);
    host.update_player_lobby_selection(
        PlayerId(1),
        Faction::ContinentalMilitia,
        FrameModelKind::IronwallSapper,
        true,
    );
    for _ in 0..20 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }
    host.deploy_match();

    // End the match via ticket depletion.
    host.sim.deduct_faction_tickets(Faction::OrbitalCrown, 999.0);
    for _ in 0..10 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(host.match_phase(), MatchPhase::MatchEnded);
    assert_eq!(c1.match_phase, MatchPhase::MatchEnded);

    // Host triggers rematch via return_to_lobby().
    host.return_to_lobby();
    for _ in 0..15 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }

    assert_eq!(host.match_phase(), MatchPhase::StagingLobby);
    assert_eq!(c1.match_phase, MatchPhase::StagingLobby);
    assert_eq!(c1.synced_match_winner, None);
    assert_eq!(host.connected_player_count(), 2);

    let sk = host.sim.skirmish_snapshot().unwrap();
    assert_eq!(sk.outcome, MatchOutcome::InProgress);
    assert!((sk.militia_tickets - cfg.starting_tickets).abs() < 0.01);
    assert!((sk.crown_tickets - cfg.starting_tickets).abs() < 0.01);
    assert!(sk.zones.iter().all(|z| z.owner.is_none() && z.control.abs() < 1e-4));

    let hp = host.player_state(PlayerId(1)).unwrap();
    assert!(!hp.ready);
    assert!(!hp.deployed);
    assert_eq!(hp.faction, Faction::ContinentalMilitia);
    assert_eq!(hp.selected_frame, FrameModelKind::IronwallSapper);

    let p1 = host.player_state(p1_id).unwrap();
    assert_eq!(p1.display_name, "RematchAce");
    assert_eq!(p1.core_id, p1_core);
    assert_eq!(p1.faction, Faction::OrbitalCrown);
    assert_eq!(p1.selected_frame, FrameModelKind::Spectre);
    assert!(!p1.ready);
    assert!(!p1.deployed);
    assert!(!p1.downed);
    assert_eq!(p1.health, PILOT_MAX_HEALTH);
    assert_eq!(p1.frame_drop_cooldown_sec, 0.0);
    assert_eq!(p1.core_state, NetCoreOwnership::CarriedByPilot);
    assert!(
        c1.latest_snapshot
            .as_ref()
            .is_none_or(|s| s.match_round == host.match_round()
                && s.phase == MatchPhase::StagingLobby
                && s.outcome == MatchOutcome::InProgress)
    );
    assert!(c1.cosmetic_debris.is_empty());
    assert!(c1.synced_grafts.is_empty());
    assert!(c1.synced_core_events.is_empty());
    assert!(c1.synced_zone_captures.is_empty());
    assert!(host.match_round() >= 1);
    assert_eq!(c1.match_round, host.match_round());
}

#[test]
fn stale_previous_round_snapshot_dropped_after_return_to_lobby() {
    let mut host = build_host(SkirmishConfig::default());
    let addr = host.local_addr();
    let mut c1 = ClientNetSession::connect_loopback(addr, 9501).unwrap();
    pump_connected(&mut host, &mut [&mut c1]);

    host.deploy_match();
    for _ in 0..15 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(host.match_phase(), MatchPhase::ActiveMatch);
    assert_eq!(c1.match_phase, MatchPhase::ActiveMatch);
    let mut stale_pkt: AuthoritativeSnapshotPacket =
        c1.latest_snapshot.clone().expect("active round snapshot");
    stale_pkt.match_round = 0;
    stale_pkt.phase = MatchPhase::ActiveMatch;

    host.return_to_lobby();
    for _ in 0..15 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(host.match_round(), 1);
    assert_eq!(c1.match_round, 1);
    assert_eq!(c1.match_phase, MatchPhase::StagingLobby);
    assert!(
        c1.latest_snapshot
            .as_ref()
            .is_none_or(|s| s.match_round == 1 && s.phase == MatchPhase::StagingLobby)
    );

    // Inject an in-flight previous-round (round 0, ActiveMatch) snapshot directly from the server.
    host.core.server.broadcast_message(
        renet::DefaultChannel::Unreliable,
        serde_json::to_vec(&stale_pkt).unwrap(),
    );
    for _ in 0..10 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(
        c1.match_phase,
        MatchPhase::StagingLobby,
        "stale previous-round snapshot must NOT flip client back out of StagingLobby"
    );
    assert_eq!(c1.match_round, 1);
    assert!(
        c1.latest_snapshot
            .as_ref()
            .is_none_or(|s| s.match_round >= 1 && s.phase == MatchPhase::StagingLobby),
        "stale previous-round snapshot must be dropped"
    );
}

#[test]
fn enemy_infantry_damages_opposing_human_chassis_and_blocks_friendly_fire() {
    let mut scene = SectorScene::load_glb(repo_path("assets/scenes/concord_valley.glb")).unwrap();
    scene.unit_spawners.clear();
    // Place one Militia Infantry near MILITIA_SPAWN_PAD and one Crown Infantry near CROWN_SPAWN_PAD.
    scene.unit_spawners.push(UnitSpawner {
        name: "TestMilitiaInf".to_string(),
        unit: SpawnerUnitKind::Infantry,
        faction: Faction::ContinentalMilitia,
        position: MILITIA_SPAWN_PAD + Vec3::new(10.0, 0.0, 0.0),
        yaw: 0.0,
    });
    scene.unit_spawners.push(UnitSpawner {
        name: "TestCrownInf".to_string(),
        unit: SpawnerUnitKind::Infantry,
        faction: Faction::OrbitalCrown,
        position: CROWN_SPAWN_PAD + Vec3::new(-10.0, 0.0, 0.0),
        yaw: 0.0,
    });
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
    let mut host = HostNetSession::bind_loopback(0, &scene, sim, SkirmishConfig::default()).unwrap();
    let addr = host.local_addr();
    let mut c_crown = ClientNetSession::connect_loopback(addr, 9601).unwrap();
    pump_connected(&mut host, &mut [&mut c_crown]);
    let crown_id = match c_crown.state {
        ClientConnectionState::Connected { player_id, .. } => player_id,
        _ => panic!("crown not connected"),
    };
    c_crown.send_lobby_selection(Faction::OrbitalCrown, FrameModelKind::Vanguard, true);
    for _ in 0..20 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c_crown.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }
    host.deploy_match();

    let militia_fid = match host.player_state(PlayerId(1)).unwrap().core_state {
        NetCoreOwnership::AutonomousFrame(fid) => fid,
        other => panic!("expected Militia host frame, got {other:?}"),
    };
    let crown_fid = match host.player_state(crown_id).unwrap().core_state {
        NetCoreOwnership::AutonomousFrame(fid) => fid,
        other => panic!("expected Crown frame, got {other:?}"),
    };
    // Place Crown Chassis right in range of Militia Infantry (and far from Crown Infantry? No:
    // test Militia Chassis near Militia Infantry ONLY first -> zero friendly fire).
    let militia_hull_before = host
        .sim
        .frames()
        .into_iter()
        .find(|f| f.id == militia_fid)
        .unwrap()
        .hull;
    let crown_hull_before = host
        .sim
        .frames()
        .into_iter()
        .find(|f| f.id == crown_fid)
        .unwrap()
        .hull;
    // Move Crown Chassis right next to Militia Infantry so Militia Infantry shoots Crown Chassis.
    let mil_inf_pos = host
        .sim
        .skirmish_snapshot()
        .unwrap()
        .infantry
        .into_iter()
        .find(|i| i.faction == Faction::ContinentalMilitia)
        .unwrap()
        .position;
    host.sim
        .set_frame_pose(crown_fid, mil_inf_pos + Vec3::new(6.0, 0.0, 0.0), 0.0);
    // Keep Militia Chassis right next to Militia Infantry too -> friendly fire MUST NOT damage it.
    host.sim
        .set_frame_pose(militia_fid, mil_inf_pos + Vec3::new(2.0, 0.0, 0.0), 0.0);

    for _ in 0..90 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c_crown.step(NetInputFrame::default(), FIXED_DT);
    }

    let militia_hull_after = host
        .sim
        .frames()
        .into_iter()
        .find(|f| f.id == militia_fid)
        .unwrap()
        .hull;
    let crown_hull_after = host
        .sim
        .frames()
        .into_iter()
        .find(|f| f.id == crown_fid)
        .unwrap()
        .hull;
    assert!(
        crown_hull_after < crown_hull_before,
        "opposing Militia Infantry must damage Crown human Chassis ({crown_hull_after} vs {crown_hull_before})"
    );
    assert!(
        (militia_hull_after - militia_hull_before).abs() < 1e-4,
        "friendly Militia Infantry must NOT damage Militia human Chassis ({militia_hull_after} vs {militia_hull_before})"
    );
}

#[test]
fn remote_fire_pvp_hitscan_replicates_health_downed_and_cooldowns() {
    let mut scene = SectorScene::load_glb(repo_path("assets/scenes/concord_valley.glb")).unwrap();
    scene.unit_spawners.clear();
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
    let mut host = HostNetSession::bind_loopback(0, &scene, sim, SkirmishConfig::default()).unwrap();
    let addr = host.local_addr();
    let mut c_shooter = ClientNetSession::connect_loopback(addr, 9701).unwrap();
    let mut c_target = ClientNetSession::connect_loopback(addr, 9702).unwrap();
    pump_connected(&mut host, &mut [&mut c_shooter, &mut c_target]);

    let shooter_id = match c_shooter.state {
        ClientConnectionState::Connected { player_id, .. } => player_id,
        _ => panic!("shooter not connected"),
    };
    let target_id = match c_target.state {
        ClientConnectionState::Connected { player_id, .. } => player_id,
        _ => panic!("target not connected"),
    };
    c_shooter.send_lobby_selection(Faction::OrbitalCrown, FrameModelKind::Vanguard, true);
    c_target.send_lobby_selection(Faction::ContinentalMilitia, FrameModelKind::Minuteman, true);
    for _ in 0..20 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c_shooter.step(NetInputFrame::default(), FIXED_DT);
        c_target.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }
    host.deploy_match();

    // Walk shooter (Crown) within 10m of target (Militia) at the Militia pad.
    let target_pos = Vec3::from_array(host.player_state(target_id).unwrap().position);
    let firing_spot = target_pos + Vec3::new(10.0, 0.0, 0.0);
    for _ in 0..600 {
        let s_pos = Vec3::from_array(host.player_state(shooter_id).unwrap().position);
        let to_spot = firing_spot - s_pos;
        let dist = Vec3::new(to_spot.x, 0.0, to_spot.z).length();
        host.step(NetInputFrame::default(), FIXED_DT);
        c_shooter.step(
            NetInputFrame {
                yaw: (-to_spot.x).atan2(-to_spot.z),
                move_forward: if dist > 1.2 { 1.0 } else { 0.0 },
                frame_dash: true,
                ..NetInputFrame::default()
            },
            FIXED_DT,
        );
        c_target.step(NetInputFrame::default(), FIXED_DT);
        if dist <= 1.5 {
            break;
        }
    }
    // Wait a moment for server ack so shooter stands still, then fire directly at target until downed!
    let target_now = Vec3::from_array(host.player_state(target_id).unwrap().position);
    let shooter_now = Vec3::from_array(host.player_state(shooter_id).unwrap().position);
    let aim = target_now - shooter_now;
    let aim_yaw = (-aim.x).atan2(-aim.z);
    for tick in 0..160 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c_shooter.step(
            NetInputFrame {
                yaw: aim_yaw,
                pitch: 0.0,
                // Pulse fire every few ticks so both auto and semi-auto weapons fire cleanly.
                fire: tick % 2 == 0,
                ..NetInputFrame::default()
            },
            FIXED_DT,
        );
        c_target.step(NetInputFrame::default(), FIXED_DT);
        if host.player_state(target_id).unwrap().downed {
            break;
        }
        thread::sleep(Duration::from_millis(1));
    }

    // Also destroy target's Chassis so frame_drop_cooldown_sec replicates non-zero.
    if let NetCoreOwnership::AutonomousFrame(fid) = host.player_state(target_id).unwrap().core_state
    {
        host.destroy_frame_and_sync(fid);
    }
    for _ in 0..12 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c_shooter.step(NetInputFrame::default(), FIXED_DT);
        c_target.step(NetInputFrame::default(), FIXED_DT);
        thread::sleep(Duration::from_millis(2));
    }

    let rep_target = c_target
        .latest_snapshot
        .as_ref()
        .expect("target snapshot")
        .players
        .iter()
        .find(|p| p.player_id == target_id)
        .expect("target replicated in snapshot");
    assert!(rep_target.downed, "remote PvP hitscan must down opposing Pilot and replicate downed=true");
    assert_eq!(rep_target.health, 0.0, "replicated health must be 0.0 when downed");
    assert!(
        rep_target.respawn_timer_sec > 0.0,
        "replicated respawn_timer_sec must be > 0.0 when downed"
    );
    assert!(
        rep_target.frame_drop_cooldown_sec > 0.0,
        "replicated frame_drop_cooldown_sec must be > 0.0 after Chassis loss"
    );
}

#[test]
fn switching_from_autonomous_frame_a_to_b_leaves_a_inert_without_duplicate_core() {
    let mut host = build_host(SkirmishConfig::default());
    let addr = host.local_addr();
    let mut c1 = ClientNetSession::connect_loopback(addr, 9801).unwrap();
    pump_connected(&mut host, &mut [&mut c1]);
    let (p1_id, p1_core) = match c1.state {
        ClientConnectionState::Connected { player_id, core_id } => (player_id, core_id),
        _ => panic!("c1 not connected"),
    };
    host.deploy_match();

    let frame_a = match host.player_state(p1_id).unwrap().core_state {
        NetCoreOwnership::AutonomousFrame(fid) => fid,
        other => panic!("expected AutonomousFrame(A), got {other:?}"),
    };
    let p1_pos = Vec3::from_array(host.player_state(p1_id).unwrap().position);
    let frame_b = host
        .sim
        .spawn_frame(FrameModelKind::RangerCourier, p1_pos + Vec3::new(1.5, 0.0, 0.0), 0.0);

    // Embark into inert Chassis B via interact_frame while AutonomousFrame(A) holds p1_core.
    for _ in 0..10 {
        host.step(NetInputFrame::default(), FIXED_DT);
        c1.step(
            NetInputFrame {
                interact_frame: true,
                ..NetInputFrame::default()
            },
            FIXED_DT,
        );
        if matches!(
            host.player_state(p1_id).unwrap().core_state,
            NetCoreOwnership::PilotedFrame(fid) if fid == frame_b
        ) {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }

    assert_eq!(
        host.player_state(p1_id).unwrap().core_state,
        NetCoreOwnership::PilotedFrame(frame_b)
    );
    let frames = host.sim.frames();
    let fa = frames.iter().find(|f| f.id == frame_a).unwrap();
    let fb = frames.iter().find(|f| f.id == frame_b).unwrap();
    assert_eq!(
        fa.power,
        ChassisPowerState::Inert,
        "old AutonomousFrame(A) must become Inert when Pilot switches to Chassis B"
    );
    assert!(!fa.occupied_by_pilot);
    assert_eq!(fb.power, ChassisPowerState::Powered { core: p1_core });
    assert!(fb.occupied_by_pilot);
    let core_count = frames
        .iter()
        .filter(|f| matches!(f.power, ChassisPowerState::Powered { core } if core == p1_core))
        .count();
    assert_eq!(
        core_count, 1,
        "personal LanternCoreId must never exist in two Chassis simultaneously"
    );
}
