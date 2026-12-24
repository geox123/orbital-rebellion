//! One isolated Rapier world per Sector. Broken walls share the same rubble
//! pile, scenery and moving Chassis. No impulse feeds back into gameplay.
use super::{
    BrokenCover, DynamicMeshes, Noise, Quat, SceneVertex, Vec3,
    impacts::{Hit, Strike},
    sections::{self, Section},
    shards::{self, Chip, Substance},
};
use glam::vec3;
use orbital_rebellion_engine::{ColliderSpec, SectorScene};
use rapier3d::prelude::*;

const DT: f32 = 1. / 60.;
const MAX_TICK: usize = 300;
const MAX_STEPS: usize = 6;
const WATER: f32 = -0.15;

struct Part {
    body: Option<RigidBodyHandle>,
    release: usize,
    velocity: Vec3,
    spin: Vec3,
    pos: Vec3,
    rot: Quat,
    settled: bool,
    splashed: bool,
    shattered: bool,
    chip: Option<Chip>,
}

struct Fall {
    start: usize,
    parts: Vec<Part>,
    tick: usize,
    hits: Vec<(f32, Hit)>,
}

pub(crate) struct DebrisWorld {
    world: Box<PhysicsWorld>,
    scenery: Vec<(String, ColliderHandle)>,
    ram: Option<RigidBodyHandle>,
    tick: usize,
    seen: usize,
}

pub(crate) struct Structure {
    sections: Vec<Section>,
    fall: Option<Fall>,
}

fn rapier(v: Vec3) -> Vector {
    Vector::new(v.x, v.y, v.z)
}

// The ram can still shatter a section. Ignore it when looking for a
// resting surface, otherwise a cloud of dust travels up the Chassis.
fn strongest_contact(
    world: &PhysicsWorld,
    collider: ColliderHandle,
    include_ram: bool,
) -> Option<(&ContactPair, f32)> {
    world
        .contact_pairs_with(collider)
        .filter_map(|pair| {
            if !pair.has_any_active_contact() {
                return None;
            }
            let other = if pair.collider1 == collider {
                pair.collider2
            } else {
                pair.collider1
            };
            if !include_ram
                && world.colliders[other]
                    .parent()
                    .is_some_and(|h| world.bodies[h].is_kinematic())
            {
                return None;
            }
            Some((pair, pair.total_impulse_magnitude()))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

fn strike(
    world: &PhysicsWorld,
    collider: ColliderHandle,
    (pair, impulse): (&ContactPair, f32),
    mass: f32,
    material: Option<Substance>,
) -> Option<Hit> {
    let (manifold, contact) = pair.find_deepest_contact()?;
    // Anchor the burst on the surface struck. Orient its normal toward
    // the falling piece regardless of the pair order chosen by Rapier.
    let n = manifold.data.normal;
    let (other, local, normal) = if pair.collider1 == collider {
        (pair.collider2, contact.local_p2, -n)
    } else {
        (pair.collider1, contact.local_p1, n)
    };
    let point = world.colliders[other].position().transform_point(local);
    Some(Hit::Dry(Strike {
        pos: vec3(point.x, point.y, point.z),
        normal: vec3(normal.x, normal.y, normal.z).normalize_or(Vec3::Y),
        speed: impulse / mass,
        material,
    }))
}

impl Structure {
    pub fn bake(name: &str, verts: &[SceneVertex], idx: &[u32]) -> Option<Self> {
        if name.starts_with("Crate") {
            return None;
        }
        Some(Self {
            sections: sections::cut(name, verts, idx),
            fall: None,
        })
    }

    pub fn frozen(&self) -> bool {
        // A first impact can set Part::settled while the body is still moving.
        self.fall.as_ref().is_some_and(|f| f.tick >= MAX_TICK)
    }

    pub fn geometry(&self, out: &mut DynamicMeshes, c: &BrokenCover) {
        let Some(f) = self.fall.as_ref() else {
            return;
        };
        for (i, p) in f.parts.iter().enumerate() {
            if p.shattered {
                continue;
            }
            if let Some(chip) = p.chip {
                chip.draw(out, p.pos, p.rot);
                continue;
            }
            let s = &self.sections[i];
            // Reveal staggered courses beneath the rendered facing as the
            // mortar gives way. Their silhouette remains after settling.
            if !s.bonds.is_empty() && f.tick > p.release + 5 {
                for chip in &s.bonds {
                    chip.draw(out, p.pos + p.rot * chip.offset, p.rot * chip.basis);
                }
                continue;
            }
            if c.name.starts_with("Foundry")
                && c.name != "FoundryBalcony"
                && s.half.min_element() > 0.065
            {
                // Inset the broken core. Leave sash frames, vents and lintels
                // outside the volume of the wall.
                let lo = (s.center - s.half).max(c.center - c.half_extents);
                let hi = (s.center + s.half).min(c.center + c.half_extents);
                if (hi - lo).min_element() > 0.085 {
                    let tint = 0.87 + 0.13 * (s.center.x * 3.95 + s.center.y * 7.43).sin();
                    let start = out.outlined_verts.len();
                    super::append_oriented_box(
                        &mut out.outlined_verts,
                        &mut out.outlined_indices,
                        p.pos + p.rot * ((hi + lo) * 0.5 - s.center),
                        p.rot,
                        (hi - lo) * Vec3::new(0.433, 0.466, 0.473),
                        [0.236 * tint, 0.11 * tint, 0.059 * tint, 1.],
                    );
                    // The interior mortar bed turns with the detached block.
                    for v in &mut out.outlined_verts[start..] {
                        let q = p.rot.inverse() * (Vec3::from(v.position) - p.pos) + s.center;
                        let n = p.rot.inverse() * Vec3::from(v.normal);
                        v.material_id = super::volume::MORTAR | super::volume::DETACHED;
                        v.uv = super::volume::plane_uv(q, n).to_array();
                    }
                }
            }
            let offset = out.outlined_verts.len() as u32;
            out.outlined_verts.extend(s.vertices.iter().map(|v| {
                let normal = (p.rot * Vec3::from(v.normal))
                    .normalize_or(Vec3::Y)
                    .to_array();
                SceneVertex {
                    position: (p.pos + p.rot * Vec3::from(v.position)).to_array(),
                    normal,
                    outline_normal: normal,
                    ..*v
                }
            }));
            out.outlined_indices
                .extend(offset..offset + s.vertices.len() as u32);
        }
    }

    pub fn effects(&self, out: &mut DynamicMeshes, c: &BrokenCover, eye: Vec3, quality: u32) {
        if let Some(f) = &self.fall {
            super::impacts::show(out, c, eye, quality, &f.hits);
        }
    }
}

impl DebrisWorld {
    pub fn new(scene: &SectorScene) -> Self {
        let mut world = Box::new(PhysicsWorld::new());
        world.gravity = Vector::new(0., -12., 0.);
        world.integration_parameters.dt = DT;
        world.integration_parameters.num_solver_iterations = 5;
        world
            .integration_parameters
            .normalized_max_corrective_velocity = 2.5;
        let mut scenery = Vec::with_capacity(scene.colliders.len());
        for solid in &scene.colliders {
            let builder = match &solid.spec {
                ColliderSpec::Cuboid {
                    center,
                    rotation,
                    half_extents: h,
                } => {
                    let q = rotation.normalize();
                    ColliderBuilder::cuboid(h.x, h.y, h.z).position(Pose::from_parts(
                        rapier(*center),
                        Rotation::from_xyzw(q.x, q.y, q.z, q.w),
                    ))
                }
                ColliderSpec::ConvexHull { vertices } => {
                    let points = vertices.iter().copied().map(rapier).collect::<Vec<_>>();
                    let Some(hull) = ColliderBuilder::convex_hull(&points) else {
                        continue;
                    };
                    hull
                }
                ColliderSpec::Trimesh { vertices, indices } => {
                    let points = vertices.iter().copied().map(rapier).collect();
                    let Ok(mesh) = ColliderBuilder::trimesh(points, indices.clone()) else {
                        continue;
                    };
                    mesh
                }
            };
            let handle = world.colliders.insert(builder.friction(0.87));
            scenery.push((solid.name.clone(), handle));
        }
        Self {
            world,
            scenery,
            ram: None,
            tick: 0,
            seen: 0,
        }
    }

    fn reset(&mut self) {
        let handles: Vec<_> = self.world.bodies.iter().map(|(h, _)| h).collect();
        for h in handles {
            self.world.remove_body(h);
        }
        for (_, handle) in &self.scenery {
            self.world.colliders[*handle].set_enabled(true);
        }
        self.ram = None;
        self.tick = 0;
        self.seen = 0;
    }

    /// Use the first break as a shared clock. Skip quiet intervals and cap
    /// catch-up once per render, regardless of how many pieces came down.
    pub fn advance<'a>(
        &mut self,
        broken: &[BrokenCover],
        chassis: Option<Vec3>,
        structures: impl Iterator<Item = (&'static str, &'a mut Structure)>,
    ) {
        if broken.is_empty() && self.seen == 0 {
            return;
        }
        let ticks = |c: &BrokenCover| (c.age / DT).round() as usize;
        let now = broken.first().map_or(0, ticks);
        let rewind = now < self.tick || broken.len() < self.seen;
        if rewind {
            self.reset();
        }
        // A bridge span has a single visual root but four separate colliders.
        // Disable each original solid before any of its fragments are inserted.
        for piece in &broken[self.seen..] {
            if let Some((_, h)) = self.scenery.iter().find(|(name, _)| *name == piece.name) {
                self.world.colliders[*h].set_enabled(false);
            }
        }
        self.seen = broken.len();
        let mut active = Vec::new();
        for (name, structure) in structures {
            if rewind {
                structure.fall = None;
            }
            let Some(c) = broken.iter().find(|c| c.name == name) else {
                continue;
            };
            let fall = structure.fall.get_or_insert_with(|| {
                Fall::new(&structure.sections, c, now.saturating_sub(ticks(c)))
            });
            if fall.tick < MAX_TICK {
                active.push((fall, &structure.sections, c));
            }
        }
        if active.is_empty() {
            self.move_chassis(None);
            self.tick = now;
            return;
        }
        for _ in 0..MAX_STEPS {
            let first = active
                .iter()
                .filter(|(f, _, _)| f.tick < MAX_TICK)
                .map(|(f, _, _)| f.start)
                .min()
                .unwrap_or(now);
            self.tick = self.tick.max(first);
            if self.tick >= now {
                break;
            }
            self.move_chassis(chassis);
            for (fall, sections, c) in &mut active {
                if fall.start <= self.tick && fall.tick < MAX_TICK {
                    fall.release(&mut self.world, sections, c);
                }
            }
            self.world.step();
            // All structures read the same contact graph. It still refers
            // to the parent colliders until the next Rapier step.
            let mut retired = Vec::new();
            for (fall, sections, c) in &mut active {
                if fall.start <= self.tick && fall.tick < MAX_TICK {
                    fall.update(&mut self.world, sections, c, &mut retired);
                }
            }
            for body in retired {
                self.world.remove_body_with_colliders(body, true);
            }
            self.tick += 1;
        }
    }

    fn move_chassis(&mut self, chassis: Option<Vec3>) {
        if let Some(feet) = chassis {
            let target = rapier(feet + vec3(0., 3.52, 0.));
            // One-way contact. The same kinematic Chassis that drove into
            // the building keeps displacing rubble during the follow-through.
            let ram = *self.ram.get_or_insert_with(|| {
                self.world
                    .insert(
                        RigidBodyBuilder::kinematic_position_based().translation(target),
                        ColliderBuilder::capsule_y(2.03, 1.46).friction(0.44),
                    )
                    .0
            });
            let body = &mut self.world.bodies[ram];
            let dist = target - body.translation();
            if dist.length_squared() > 9. {
                // A jump across the map should not sweep through other piles.
                body.set_translation(target, true);
            }
            body.set_next_kinematic_translation(
                body.translation() + (target - body.translation()).clamp_length_max(0.38),
            );
        } else if let Some(ram) = self.ram.take() {
            self.world.remove_body_with_colliders(ram, true);
        }
    }
}

impl Fall {
    fn new(sections: &[Section], c: &BrokenCover, start: usize) -> Self {
        let bridge = c.name.starts_with("BridgeDeck");
        let brick = c.name.starts_with("Foundry");
        let incoming = c.direction.with_y(0.).normalize_or(Vec3::NEG_Z);
        let across = incoming.cross(Vec3::Y);
        let mut rng = Noise(8913);
        let parts = sections
            .iter()
            .map(|s| {
                let delta = s.center - c.impact;
                let dist = delta.with_y(0.).length();
                let lateral = delta.dot(across);
                let side = if lateral.abs() < 0.12 {
                    if rng.sample() < 0.5 { -1. } else { 1. }
                } else {
                    lateral.signum()
                };
                let y = s.center.y;
                let roof = if bridge { y > 5.8 } else { y > 6.55 };
                let front = (1. - dist / 8.).clamp(0., 1.);
                let core = (1. - lateral.abs() / 4.6).clamp(0., 1.);
                let deck = bridge && y < 0.59;
                // Let the loss of support travel along the span and up to the ridge.
                let lag = if roof { 0.19 } else { 0. } + if deck { 0.11 } else { 0. };
                let delay = 0.023 * dist + lag + 0.049 * rng.sample() + 0.016 * (y - 3.).max(0.);
                let strength = if brick {
                    0.66
                } else if deck {
                    0.12
                } else if roof {
                    0.51
                } else {
                    1.
                };
                let lateral_speed = side * (0.58 + 1.47 * core + 1.20 * rng.sample()) * strength;
                let lift = if roof || deck {
                    -0.55
                } else {
                    front * (0.32 + 1.91 * rng.sample())
                };
                let v = incoming * ((0.36 + front * 3.75 + 1.43 * rng.sample()) * strength)
                    + across * lateral_speed
                    + Vec3::Y * lift;
                let spin = (Vec3::new(rng.sample() - 0.5, rng.sample() - 0.5, rng.sample() - 0.5)
                    * 4.8
                    + incoming * side * 1.7
                    + across * (y - 2.).clamp(-1., 1.))
                    * if deck {
                        0.43
                    } else if brick {
                        0.61
                    } else {
                        0.93
                    };
                Part {
                    body: None,
                    release: (delay / DT) as usize,
                    velocity: v,
                    spin,
                    pos: s.center,
                    rot: Quat::IDENTITY,
                    settled: false,
                    splashed: false,
                    shattered: false,
                    chip: None,
                }
            })
            .collect();
        Self {
            start,
            parts,
            tick: 0,
            hits: Vec::new(),
        }
    }

    fn release(&mut self, world: &mut PhysicsWorld, sections: &[Section], c: &BrokenCover) {
        let brick = c.name.starts_with("Foundry");
        for (p, s) in self.parts.iter_mut().zip(sections) {
            if self.tick != p.release {
                continue;
            }
            // A little clearance between collision proxies avoids launching
            // adjacent panels as they detach on successive ticks.
            let h = (s.half * 0.90).max(Vec3::splat(0.034));
            let rb = RigidBodyBuilder::dynamic()
                .translation(rapier(s.center))
                .linvel(rapier(p.velocity))
                .angvel(rapier(p.spin).clamp_length_max(4.2))
                .angular_damping(1.08)
                .linear_damping(0.36)
                .soft_ccd_prediction(0.23);
            let solid = ColliderBuilder::cuboid(h.x, h.y, h.z)
                .density(if brick { 1350. } else { 530. })
                .friction(0.86)
                .restitution(if brick { 0.09 } else { 0.18 });
            p.body = Some(world.insert(rb, solid).0);
        }
    }

    fn update(
        &mut self,
        world: &mut PhysicsWorld,
        sections: &[Section],
        c: &BrokenCover,
        retired: &mut Vec<RigidBodyHandle>,
    ) {
        let bridge = c.name.starts_with("BridgeDeck");
        self.tick += 1;
        // Budget per breach plus a shared ceiling. Leave room for pieces
        // that break when they strike the floor after the initial blow.
        let limit = if bridge {
            106
        } else if c.name.starts_with("Foundry") {
            240
        } else {
            146
        };
        let mut free = (sections.len() + limit)
            .saturating_sub(self.parts.len())
            .min(820usize.saturating_sub(world.bodies.len()));
        let mut spawned = Vec::new();
        for (i, p) in self.parts.iter_mut().enumerate() {
            let Some(h) = p.body else { continue };
            let half = p.chip.map_or_else(|| sections[i].half, |chip| chip.half);
            let body = &mut world.bodies[h];
            // A shallow collision proxy catching the ram can otherwise turn
            // an entire lintel edge-on in a single frame.
            let omega = body.angvel();
            let max_spin = if p.chip.is_some() { 8.1 } else { 4.2 };
            if omega.length_squared() > max_spin * max_spin {
                body.set_angvel(omega.clamp_length_max(max_spin), false);
            }
            let tr = body.translation();
            let previous = p.pos;
            let old_bottom = previous.y - (p.rot.inverse() * Vec3::Y).abs().dot(half);
            p.pos = Vec3::new(tr.x, tr.y, tr.z);
            if bridge
                && (p.pos.x + 36.).abs() < 4.92
                && p.pos.y < WATER + half.y * 0.6
                && !body.is_sleeping()
            {
                let submersion = ((WATER + half.y * 0.6 - p.pos.y) / (0.1 + half.y)).clamp(0., 1.);
                let v = body.linvel();
                let lift = (21. * submersion - 3.2 * v.y).max(0.);
                let impulse = Vector::new(-v.x * 1.17, lift, 0.42 - v.z * 1.17) * DT * body.mass();
                body.apply_impulse(impulse, false);
            }
            let r = body.rotation();
            p.rot = Quat::from_xyzw(r.x, r.y, r.z, r.w);
            if self.tick == MAX_TICK {
                // Keep the settled collision shape for later falls at no
                // further integration cost. Its last rendered pose is unchanged.
                body.set_body_type(RigidBodyType::Fixed, false);
                continue;
            }
            let bottom = p.pos.y - (p.rot.inverse() * Vec3::Y).abs().dot(half);
            let wet = bridge && !p.splashed && (p.pos.x + 36.).abs() < 4.92 && bottom <= WATER;
            // Revisit hard impulses even after a smaller initial knock.
            // Direct hits split the nearest courses first. Remote pieces
            // need a real high-energy contact to break a second time.
            if !wet
                && free > 1
                && p.chip.is_none()
                && self.tick < MAX_TICK - 90
                && let Some(material) = sections[i].substance
                && half.max_element() > 0.21
                && half.min_element() > 0.041
            {
                let seed = (i as u32).wrapping_mul(0x9e3779b9) ^ 0x914353a7;
                let age = self.tick - p.release;
                let delta = sections[i].center - c.impact;
                let dist = (delta * vec3(1., 0.68, 1.)).length();
                let direct = age == 2 + (seed % 6) as usize && dist < 3.45 && free > limit / 4;
                let collider = body.colliders()[0];
                let mass = body.mass();
                let threshold = if material == Substance::FiredClay {
                    2.65
                } else {
                    4.1
                };
                let hard = if !direct && age > 8 {
                    strongest_contact(world, collider, true)
                        .filter(|(_, impulse)| *impulse > mass * threshold)
                } else {
                    None
                };
                if direct || hard.is_some() {
                    let chips = shards::split(half, material, seed);
                    if (2..=free).contains(&chips.len()) {
                        let b = &world.bodies[h];
                        let v = b.linvel().clamp_length_max(13.);
                        let w = b.angvel().clamp_length_max(4.2);
                        retired.push(h);
                        p.body = None;
                        p.shattered = true;
                        free -= chips.len();
                        let hit = hard
                            .and_then(|pair| strike(world, collider, pair, mass, Some(material)))
                            .unwrap_or(Hit::Split(p.pos, material));
                        self.hits.push((self.tick as f32 * DT, hit));
                        for chip in chips {
                            let offset = p.rot * chip.offset;
                            let inherited = v + w.cross(rapier(offset));
                            let motion = vec3(inherited.x, inherited.y, inherited.z);
                            spawned.push(p.spawn(world, chip, motion, direct, self.tick));
                        }
                        continue;
                    }
                }
            }
            let mut impact_time = self.tick as f32 * DT;
            let contact = if wet {
                p.splashed = true;
                let body = &mut world.bodies[h];
                body.set_linvel(body.linvel() * 0.41, true);
                body.set_angular_damping(2.5);
                // A chip split underwater still receives drag but never
                // crossed the surface. Sweep the others to first contact.
                (old_bottom > WATER).then(|| {
                    let fraction = (old_bottom - WATER) / (old_bottom - bottom);
                    impact_time -= (1. - fraction) * DT;
                    Hit::Water(previous.lerp(p.pos, fraction).with_y(WATER))
                })
            } else if p.settled || p.chip.is_some() || self.tick < p.release + 8 {
                continue;
            } else {
                // Use actual collision points on the terrain, walls or other
                // debris. Ignore the immediate release impulse from the ram.
                let body = &world.bodies[h];
                let collider = body.colliders()[0];
                let mass = body.mass();
                strongest_contact(world, collider, false)
                    .filter(|(_, impulse)| *impulse >= 0.38 * mass)
                    .and_then(|pair| strike(world, collider, pair, mass, sections[i].substance))
            };
            if let Some(hit) = contact {
                p.settled = true;
                if p.chip.is_none() || (wet && i % 7 == 0) {
                    self.hits.push((impact_time, hit));
                }
            }
        }
        self.parts.extend(spawned);
    }
}

impl Part {
    fn spawn(
        &self,
        world: &mut PhysicsWorld,
        chip: Chip,
        inherited: Vec3,
        direct: bool,
        release: usize,
    ) -> Self {
        let mut rand = Noise(chip.seed ^ 0xbaa1f017);
        let pos = self.pos + self.rot * chip.offset;
        let rot = self.rot * chip.basis;
        let brick = chip.kind == Substance::FiredClay;
        let h = (chip.half * if brick { 0.965 } else { 0.81 }).max(Vec3::splat(0.019));
        let scale = if direct { 1. } else { 0.55 };
        let burst = (self.rot * chip.offset).normalize_or(Vec3::Y) * (0.36 + 1.55 * rand.sample())
            + vec3(
                rand.sample() - 0.5,
                rand.sample() * 1.84,
                rand.sample() - 0.5,
            );
        let velocity = inherited + burst * scale;
        let spin = vec3(
            rand.sample() - 0.5,
            rand.sample() - 0.5,
            rand.sample() - 0.5,
        ) * 9.;
        let rb = RigidBodyBuilder::dynamic()
            .pose(Pose::from_parts(
                rapier(pos),
                Rotation::from_xyzw(rot.x, rot.y, rot.z, rot.w),
            ))
            .linvel(rapier(velocity))
            .angvel(rapier(spin))
            .angular_damping(0.91)
            .linear_damping(0.29)
            .soft_ccd_prediction(0.095);
        let collider = ColliderBuilder::cuboid(h.x, h.y, h.z)
            .density(if brick { 1420. } else { 500. })
            .friction(0.78)
            .restitution(if brick { 0.19 } else { 0.26 });
        Self {
            body: Some(world.insert(rb, collider).0),
            release,
            velocity,
            spin,
            pos,
            rot,
            settled: false,
            splashed: false,
            shattered: false,
            chip: Some(chip),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn sector(name: &str) -> DebrisWorld {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/scenes")
            .join(format!("{name}.glb"));
        DebrisWorld::new(&SectorScene::load_glb(path).unwrap())
    }

    fn broken(name: &str) -> BrokenCover {
        BrokenCover {
            name: name.to_owned(),
            age: 0.,
            direction: Vec3::NEG_Z,
            impact: Vec3::ZERO,
            center: Vec3::ZERO,
            half_extents: Vec3::splat(0.5),
            rotation: Quat::IDENTITY,
        }
    }

    fn block(center: Vec3, radius: f32) -> Structure {
        Structure {
            sections: vec![Section {
                center,
                half: Vec3::splat(radius),
                vertices: vec![],
                substance: None,
                bonds: Vec::new(),
            }],
            fall: None,
        }
    }

    fn drop_vertically(s: &mut Structure) {
        let p = &mut s.fall.as_mut().unwrap().parts[0];
        p.velocity = Vec3::ZERO;
        p.spin = Vec3::ZERO;
        p.release = 0;
    }

    #[test]
    fn direct_hits_and_secondary_contacts_replace_the_parent_and_leave_solid_debris() {
        for (kind, direct) in [(Substance::FiredClay, true), (Substance::Timber, false)] {
            let mut world = sector("colonial_courtyard");
            let mut hits = [broken("BreachHouseFront")];
            let center = vec3(9., 3.6, 13.11);
            if direct {
                hits[0].impact = center;
            }
            let mut s = block(center, 0.28);
            s.sections[0].substance = Some(kind);
            let mut elapsed = None;
            for tick in 0..=MAX_TICK {
                hits[0].age = tick as f32 * DT;
                world.advance(&hits, None, std::iter::once(("BreachHouseFront", &mut s)));
                if tick == 0 {
                    drop_vertically(&mut s);
                }
                let parts = &s.fall.as_ref().unwrap().parts;
                if parts[0].shattered {
                    elapsed.get_or_insert(tick);
                }
            }
            let when = elapsed.expect("no secondary break");
            let impacts = &s.fall.as_ref().unwrap().hits;
            if direct {
                assert!(when <= 8);
                assert!(matches!(impacts[0].1, Hit::Split(_, Substance::FiredClay)));
            } else {
                assert!(when > 20);
                let &(time, Hit::Dry(strike)) = impacts.last().unwrap() else {
                    panic!("expected a contact on the paving");
                };
                assert!((time - when as f32 * DT).abs() < 1e-4);
                assert_eq!(strike.material, Some(Substance::Timber));
                assert!(strike.normal.y > 0.98 && strike.speed > 4.1);
                assert!(
                    strike.pos.y.abs() < 0.12,
                    "dust above paving at {:?}",
                    strike.pos
                );
            }
            let parts = &s.fall.as_ref().unwrap().parts;
            assert!(parts[0].body.is_none() && parts.len() > 2);
            assert_eq!(world.world.bodies.len(), parts.len() - 1);
            assert!(parts[1..].iter().all(|p| p.chip.unwrap().kind == kind
                && world.world.bodies[p.body.unwrap()].is_fixed()
                && p.pos.is_finite()
                && p.rot.is_normalized()));
            let mut out = DynamicMeshes::default();
            assert!(s.frozen());
            s.geometry(&mut out, &hits[0]);
            assert!(!out.outlined_indices.is_empty());
            assert!(
                out.outlined_verts
                    .iter()
                    .all(|v| v.material_id & super::super::volume::DETACHED != 0)
            );
            world.advance(&[], None, std::iter::once(("BreachHouseFront", &mut s)));
            assert!(world.world.bodies.is_empty());
        }
    }

    #[test]
    fn neighbouring_parts_can_read_contacts_during_the_same_break_tick() {
        let mut world = sector("colonial_courtyard");
        let mut hits = [broken("BreachHouseFront"), broken("BreachHouseRoof")];
        let center = vec3(9., 1.51, 13.11);
        let mut lower = block(center, 0.44);
        let mut upper = block(center + Vec3::Y * 1.09, 0.39);
        hits[0].impact = center;
        lower.sections[0].substance = Some(Substance::Timber);
        for tick in 0..75 {
            for c in &mut hits {
                c.age = tick as f32 * DT;
            }
            world.advance(
                &hits,
                None,
                [
                    ("BreachHouseFront", &mut lower),
                    ("BreachHouseRoof", &mut upper),
                ]
                .into_iter(),
            );
            if tick == 0 {
                drop_vertically(&mut lower);
                drop_vertically(&mut upper);
                let first = &mut lower.fall.as_mut().unwrap().parts[0];
                first.release = 13;
                let other = &mut upper.fall.as_mut().unwrap().parts[0];
                other.velocity = vec3(0., -1.1, 0.);
            }
        }
        assert!(lower.fall.unwrap().parts[0].shattered);
        assert!(upper.fall.unwrap().parts[0].pos.is_finite());
    }

    #[test]
    fn later_roof_debris_lands_on_earlier_wall_fragments() {
        let mut world = sector("colonial_courtyard");
        let mut wall = block(vec3(9., 0.6, 13.11), 0.5);
        let mut roof = block(vec3(9., 3.1, 13.11), 0.5);
        let mut hits = vec![broken("BreachHouseFront")];
        for frame in 0..150 {
            if frame == 24 {
                hits.push(broken("BreachHouseRoof"));
            }
            world.advance(
                &hits,
                None,
                [
                    ("BreachHouseFront", &mut wall),
                    ("BreachHouseRoof", &mut roof),
                ]
                .into_iter(),
            );
            if frame == 0 {
                drop_vertically(&mut wall);
            }
            if frame == 24 {
                drop_vertically(&mut roof);
            }
            for c in &mut hits {
                c.age += DT;
            }
        }
        let lower = wall.fall.unwrap();
        let upper = roof.fall.unwrap();
        assert_eq!(world.world.bodies.len(), 2);
        assert!((0.36..0.48).contains(&lower.parts[0].pos.y));
        assert!((1.15..1.37).contains(&upper.parts[0].pos.y));
        assert!(
            upper
                .hits
                .iter()
                .any(|(_, hit)| matches!(hit, Hit::Dry(s) if s.pos.y > 0.72 && s.normal.y > 0.90))
        );
    }

    #[test]
    fn bridge_debris_splashes_freezes_and_resets_in_real_terrain() {
        let mut world = sector("concord_valley");
        let mut deck = block(vec3(-36., 1.5, 0.), 0.19);
        let mut hits = [
            "BridgeDeck1",
            "BridgeRoof1",
            "BridgeWallNorth1",
            "BridgeWallSouth1",
        ]
        .map(broken);
        world.advance(&hits, None, std::iter::once(("BridgeDeck1", &mut deck)));
        drop_vertically(&mut deck);
        for hit in &mut hits {
            hit.age = 5.;
        }
        for step in 1..=MAX_TICK / MAX_STEPS {
            world.advance(&hits, None, std::iter::once(("BridgeDeck1", &mut deck)));
            assert_eq!(world.tick, step * MAX_STEPS);
            assert_eq!(deck.frozen(), world.tick == MAX_TICK);
        }
        let fall = deck.fall.as_ref().unwrap();
        let (pos, start) = fall
            .hits
            .iter()
            .find_map(|&(time, hit)| match hit {
                Hit::Water(pos) => Some((pos, time)),
                _ => None,
            })
            .unwrap();
        let mut out = DynamicMeshes::default();
        hits[0].age = start + 0.25;
        deck.geometry(&mut out, &hits[0]);
        deck.effects(&mut out, &hits[0], Vec3::ZERO, 0);
        let [x, z, age, strength] = out.water.uniforms()[0];
        assert_eq!((x, z), (pos.x, pos.z));
        assert!((age - 0.25).abs() < 1e-5 && strength > 0.);
        assert!(out.particle_verts.is_empty());
        assert!((-0.6..0.1).contains(&fall.parts[0].pos.y));
        assert!(world.world.bodies[fall.parts[0].body.unwrap()].is_fixed());
        assert_eq!(
            world
                .world
                .colliders
                .iter()
                .filter(|(_, c)| !c.is_enabled())
                .count(),
            4
        );
        world.advance(&[], None, std::iter::once(("BridgeDeck1", &mut deck)));
        assert!(deck.fall.is_none() && world.world.bodies.is_empty());
        assert!(!deck.frozen());
        assert!(world.world.colliders.iter().all(|(_, c)| c.is_enabled()));
    }
}
