//! Replay the carrier and mill crossings against the fitted skins. The
//! Infantry reference is the same standing capsule as in teamwork --clearance.
use super::{FIXED_DT, FrameModelKind, Shot, Vec3, look, valley_skirmish};
use crate::{chassis, frame_visuals, interpolate_combat, interpolate_frame, motion::Motion};
use glam::Mat4;
use orbital_rebellion_engine::{
    CapturePointId::{A, C},
    DualScaleNavMaps,
    Faction::ContinentalMilitia,
    FrameCombatSnapshot,
    FrameModelKind::{Aegis, Minuteman, RangerCourier},
    FramePartKind, FrameSnapshot, HeadlessSimulation, PilotInput, PilotTuning, SceneVertex,
    SectorScene, SkirmishConfig,
    TacticalCommand::OrderSquadObjective,
};
use rapier3d::parry::{
    bounding_volume::{Aabb, BoundingVolume},
    math::Pose,
    query::{ClosestPoints, PointQuery, Ray, RayCast, details::closest_points_segment_segment},
    shape::{Capsule, Segment, Triangle},
};
use std::{collections::BTreeMap, path::Path};

// Mirror posed() in surface.wgsl for the fitted Chassis. A foot can still
// have shin weight at the ankle, so a rigid ankle transform is insufficient.
fn posed(v: &SceneVertex, legs: &[Mat4; 6], model: Mat4) -> Vec3 {
    let p = Vec3::from_array(v.position).extend(1.);
    let [x, y, z] = v.outline_normal;
    let i = 3 * usize::from(p.x > 0.);
    let q = p * (1. - (x + y + z)) + legs[i] * p * x + legs[i + 1] * p * y + legs[i + 2] * p * z;
    (model * q).truncate()
}

// Test the entire triangle. Its face can intersect the capsule even if
// every vertex misses. Count axis crossings separately from grazes.
fn distance(axis: &Segment, tri: &Triangle) -> f32 {
    if tri
        .cast_local_ray(&Ray::new(axis.a, axis.b - axis.a), 1., false)
        .is_some()
    {
        return 0.;
    }
    let mut d = tri
        .distance_to_local_point(axis.a, false)
        .min(tri.distance_to_local_point(axis.b, false));
    for edge in tri.edges() {
        if let ClosestPoints::WithinMargin(p, q) =
            closest_points_segment_segment(&Pose::identity(), axis, &edge, d)
        {
            d = d.min(p.distance(q));
        }
    }
    d
}

#[test]
fn a_boot_face_can_reach_the_capsule_without_a_vertex_inside() {
    let axis = Segment::new(Vec3::Y * 0.4, Vec3::Y * 1.4);
    let face = |h| {
        Triangle::new(
            Vec3::new(-1., h, -1.),
            Vec3::new(1., h, -1.),
            Vec3::new(0., h, 1.),
        )
    };
    assert_eq!(distance(&axis, &face(1.)), 0.);
    assert!((distance(&axis, &face(1.65)) - 0.25).abs() < 1e-5);
    let edge = Triangle::new(
        Vec3::new(0.2, 1., -1.),
        Vec3::new(0.2, 1., 1.),
        Vec3::new(1., 1., 0.),
    );
    assert!((distance(&axis, &edge) - 0.2).abs() < 1e-5);
}

#[derive(Default)]
struct Contacts {
    samples: usize,
    count: usize,
    crossings: usize,
    longest: usize,
    window: usize,
    exposure: f32,
    runs: BTreeMap<u32, Vec<Run>>,
}

struct Run {
    first: u64,
    last: u64,
    depth: f32,
}

impl Contacts {
    fn record(&mut self, n: u64, id: u32, axis_distance: f32, radius: f32) {
        let depth = radius - axis_distance;
        self.count += 1;
        // Integrate the deepest contact per rifleman per picture.
        self.exposure += depth * FIXED_DT;
        self.crossings += usize::from(axis_distance == 0.);
        self.window += usize::from((243..303).contains(&n));
        let runs = self.runs.entry(id).or_default();
        if let Some(run) = runs.last_mut()
            && run.last + 1 == n
        {
            run.last = n;
            run.depth = run.depth.max(depth);
        } else {
            runs.push(Run {
                first: n,
                last: n,
                depth,
            });
        }
        self.longest = self
            .longest
            .max((n - runs.last().unwrap().first + 1) as usize);
    }
}

struct Legs<'a> {
    kind: FrameModelKind,
    skin: &'a [SceneVertex],
    faces: Vec<[usize; 3]>,
    used: Vec<usize>,
    vertices: Vec<Vec3>,
    motion: Motion,
    contacts: Contacts,
}

impl<'a> Legs<'a> {
    fn new(bodies: &'a [chassis::Body], kind: FrameModelKind) -> Self {
        let body = bodies.iter().find(|b| b.id == kind as usize).unwrap();
        let mesh = &body.parts[FramePartKind::TorsoAndLegs as usize];
        // Preserve the carrier test's boot-only baseline. On the Militia
        // route compare the whole lower leg to the static shin measurement.
        let faces: Vec<_> = mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| t.map(|i| i as usize))
            .filter(|t| {
                t.iter().any(|&i| {
                    let [_, shin, foot] = mesh.vertices[i].outline_normal;
                    if kind == Aegis {
                        foot >= 0.5
                    } else {
                        shin + foot >= 0.5
                    }
                })
            })
            .collect();
        assert!(!faces.is_empty());
        let mut used: Vec<_> = faces.iter().flatten().copied().collect();
        used.sort_unstable();
        used.dedup();
        Self {
            kind,
            skin: &mesh.vertices,
            faces,
            used,
            vertices: vec![Vec3::ZERO; mesh.vertices.len()],
            motion: Motion::default(),
            contacts: Contacts::default(),
        }
    }

    fn sample(
        &mut self,
        sim: &HeadlessSimulation,
        previous: &[FrameSnapshot],
        combat: &[FrameCombatSnapshot],
        n: u64,
        eye: Option<Vec3>,
    ) {
        let kind = self.kind;
        let motion = &mut self.motion;
        let vertices = &mut self.vertices;
        let used = &self.used;
        let totals = &mut self.contacts;
        // One simulation step per picture leaves zero interpolation time.
        // As in the recorder, only the Frame roots use the previous pose.
        // A downed Frame no longer has a walking pose. Count the live
        // frames below so an early death cannot make the clearance test pass.
        let Some((id, ..)) = sim.bot_frames_snapshot().into_iter().find(|b| b.2 == kind) else {
            return;
        };
        totals.samples += 1;
        let mut frame = sim.frames().into_iter().find(|f| f.id == id).unwrap();
        let mut c = sim.frame_combat_snapshot(frame.id).unwrap();
        assert!(matches!(
            frame.power,
            crate::ChassisPowerState::Powered { .. }
        ));
        interpolate_frame(&mut frame, previous, 0.);
        interpolate_combat(&mut c, combat, 0.);
        motion.melee(sim.bot_melee_pose(frame.id));
        let mut stride = motion.step(&[frame], FIXED_DT)[&frame.id];
        frame_visuals::seat_arms(&mut c);
        frame_visuals::brace_weapon(&mut c, n as f32 * FIXED_DT);
        chassis::align(&mut c);
        stride.stagger(sim.stagger(frame.id));
        if let Some(lift) = sim.bot_belt_lift(frame.id, 0.) {
            stride.lift = lift;
        }
        // The Militia run uses full nearby terrain adjustment throughout.
        motion.ground(&mut stride, &c, sim, eye.unwrap_or(c.position), FIXED_DT);
        stride.brace(&mut c);
        let model = Mat4::from_rotation_translation(c.tilt_rotation(), c.position);
        let legs = stride
            .matrices(kind.base_rig())
            .map(|m| Mat4::from_cols_array_2d(&m));
        for &i in used {
            vertices[i] = posed(&self.skin[i], &legs, model);
            assert!(vertices[i].is_finite());
        }
        let envelope = Aabb::from_points(used.iter().map(|&i| vertices[i]));
        let soldiers = sim.skirmish_snapshot().unwrap().infantry;
        for b in soldiers
            .iter()
            .filter(|s| s.alive && s.faction == kind.faction())
        {
            let capsule = Capsule::new(b.position + Vec3::Y * 0.4, b.position + Vec3::Y * 1.4, 0.4);
            // Always report the two soldiers from the v0.1.28 comparison,
            // including their positive gap if the crossing clears them.
            let report = kind == Aegis && n == 273 && matches!(b.id, 11 | 12);
            let bounds = capsule.local_aabb();
            if !report && !bounds.intersects(&envelope) {
                continue;
            }
            let mut d = f32::INFINITY;
            for &[i, j, k] in &self.faces {
                let triangle = Triangle::new(vertices[i], vertices[j], vertices[k]);
                if report || bounds.intersects(&triangle.local_aabb()) {
                    d = d.min(distance(&capsule.segment, &triangle));
                    if d == 0. {
                        break;
                    }
                }
            }
            if report {
                println!(
                    "frame {n}, rifleman {} gap {:+.3} m, root distance {:.3} m",
                    b.id,
                    d - capsule.radius,
                    (frame.position - b.position).with_y(0.).length()
                );
            }
            if d < capsule.radius {
                totals.record(n, b.id, d, capsule.radius);
            }
        }
    }

    fn report(&self) -> &Contacts {
        let Contacts {
            samples,
            count,
            crossings,
            longest,
            window,
            exposure,
            ..
        } = &self.contacts;
        println!(
            "{:?} | {} triangles | {samples} live frames | contacts {count} | axis crossings {crossings} | longest {longest} | depth {exposure:.3} m s",
            self.kind,
            self.faces.len()
        );
        if self.kind == Aegis {
            println!("Aegis frames 243..302 {window}");
        } else {
            for (id, runs) in &self.contacts.runs {
                for run in runs {
                    println!(
                        "{:?} rifleman {id} ticks {}–{} max depth {:.3} m",
                        self.kind, run.first, run.last, run.depth
                    );
                }
            }
        }
        &self.contacts
    }
}

fn crossing_contacts(shot: Shot, kind: FrameModelKind) -> Contacts {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models");
    let bodies = chassis::load(&root).unwrap();
    let mut legs = Legs::new(&bodies, kind);
    let mut sim = valley_skirmish(shot);
    for n in 0..540 {
        let previous = sim.frames();
        let combat = sim.frame_combat_snapshots();
        sim.step(shot.input(n), FIXED_DT);
        let view = shot.camera(n as f32 / 539., &sim, None, look(Vec3::ZERO, Vec3::NEG_Z));
        legs.sample(&sim, &previous, &combat, n, Some(view.eye));
    }
    legs.report();
    legs.contacts
}

#[test]
fn animated_arbalest_leg_clearance() {
    let stats = crossing_contacts(Shot::Reserve, FrameModelKind::Arbalest);
    assert_eq!(stats.samples, 540);
    assert_eq!(stats.crossings, 0);
    assert!(stats.count <= 4 && stats.longest <= 2 && stats.exposure < 0.005);
}

#[test]
fn animated_aegis_boot_clearance() {
    let stats = crossing_contacts(Shot::Lanes, Aegis);
    assert_eq!(stats.samples, 540);
    // Applying the walking allowance at every speed left 67 contacts,
    // seven axis crossings and 0.172 metre-seconds of penetration.
    assert!(stats.count < 60 && stats.crossings < 6 && stats.longest < 20 && stats.window < 30);
    assert!(stats.exposure < 0.15);
}

#[test]
fn animated_militia_leg_clearance_after_the_order_to_c() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let bodies = chassis::load(&assets.join("models")).unwrap();
    let mut militia = [Minuteman, RangerCourier].map(|kind| Legs::new(&bodies, kind));
    let scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb")).unwrap();
    let tuning = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
    let nav = DualScaleNavMaps::load_files(
        assets.join("nav/concord_valley_pilot.nav"),
        assets.join("nav/concord_valley_frame.nav"),
    )
    .unwrap();
    let mut sim = HeadlessSimulation::new(&scene, tuning).with_nav_maps(nav);
    sim.enable_skirmish(
        &scene,
        SkirmishConfig {
            pilot_faction: ContinentalMilitia,
            ..Default::default()
        },
    );
    sim.issue_tactical_command(OrderSquadObjective(A));
    for _ in 0..1800 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    sim.issue_tactical_command(OrderSquadObjective(C));
    for tick in 1..=1200 {
        let previous = sim.frames();
        let combat = sim.frame_combat_snapshots();
        sim.step(PilotInput::default(), FIXED_DT);
        for legs in &mut militia {
            legs.sample(&sim, &previous, &combat, tick, None);
        }
    }
    let [minuteman, ranger] = militia.each_ref().map(Legs::report);
    // Both must be alive through the old contact windows. A disabled
    // Courier before tick 1049 would miss the crossing entirely.
    assert!(minuteman.samples == 1200 && ranger.samples >= 1050);
    for stats in [minuteman, ranger] {
        assert_eq!(stats.crossings, 0);
        assert!(stats.count <= 4 && stats.longest <= 2 && stats.exposure < 0.005);
    }
}
