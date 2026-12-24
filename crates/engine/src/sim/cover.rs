//! Destruction in solo Sectors. Authored node names identify breakable solids
//! and the parts they support. They double as the renderer's stable keys.

use super::*;
use crate::scene::SceneCollider;
use crate::skirmish::Scatter;

// Ignore grazing contact below this fraction of forward speed so the KCC
// can slide around a chipped edge without taking down the next wall.
pub(super) const MIN_RAM_ALIGNMENT: f32 = 0.32;

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq)]
pub struct BrokenCover {
    pub name: String,
    pub center: Vec3,
    pub half_extents: Vec3,
    pub rotation: Quat,
    /// World-space hit and incoming direction, shared by the entire collapse.
    pub impact: Vec3,
    pub direction: Vec3,
    /// Seconds since the impact, measured on the simulation clock.
    pub age: f32,
}

#[derive(Default)]
pub(super) struct Cover {
    intact: Vec<(ColliderHandle, BrokenCover)>,
    pub(super) broken: Vec<BrokenCover>,
    pub(super) rail_hits: Option<(ColliderHandle, u8)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Assembly {
    Crate,
    HouseWall,
    HouseRoof,
    Bridge(u8),
    MillBay(u8),
    MillSouth,
    Balcony,
    Chimney,
}

fn assembly(name: &str) -> Option<Assembly> {
    Some(match name {
        "CrateWestA" | "CrateWestB" | "CrateEastA" | "CrateEastB" => Assembly::Crate,
        "BreachHouseFront" | "BreachHouseBack" | "BreachHouseWest" | "BreachHouseEast" => {
            Assembly::HouseWall
        }
        "BreachHouseRoof" => Assembly::HouseRoof,
        "FoundryBalcony" => Assembly::Balcony,
        "FoundryChimney" => Assembly::Chimney,
        "FoundrySouthWallWest" | "FoundrySouthWallEast" => Assembly::MillSouth,
        _ => {
            let (&index, part) = name.as_bytes().split_last()?;
            match (part, index) {
                (
                    b"BridgeWallNorth" | b"BridgeWallSouth" | b"BridgeRoof" | b"BridgeDeck",
                    b'0'..=b'2',
                ) => Assembly::Bridge(index - b'0'),
                (b"FoundryNorthBay", b'0'..=b'4') => Assembly::MillBay(index - b'0'),
                _ => return None,
            }
        }
    })
}

impl BrokenCover {
    fn horizontal_gap(&self, pos: Vec3) -> Vec3 {
        let local = self.rotation.inverse() * (pos - self.center);
        let nearest = local.clamp(-self.half_extents, self.half_extents);
        (self.rotation * (local - nearest)).with_y(0.)
    }
}

impl Cover {
    pub(super) fn register(
        &mut self,
        source: &SceneCollider,
        handle: ColliderHandle,
        has_mill: bool,
    ) {
        let Some(group) = assembly(&source.name) else {
            return;
        };
        // The Courtyard's climbing chimney shares a name with the Valley mill.
        if !has_mill
            && matches!(
                group,
                Assembly::MillBay(_) | Assembly::MillSouth | Assembly::Chimney | Assembly::Balcony
            )
        {
            return;
        }
        if let ColliderSpec::Cuboid {
            center,
            half_extents,
            rotation,
        } = source.spec
        {
            self.intact.push((
                handle,
                BrokenCover {
                    name: source.name.clone(),
                    center,
                    half_extents,
                    rotation: normalize_quat(rotation),
                    impact: Vec3::ZERO,
                    direction: Vec3::ZERO,
                    age: 0.0,
                },
            ));
        }
    }

    pub(super) fn can_break(&self, handle: ColliderHandle, breach: bool) -> bool {
        self.intact
            .iter()
            .any(|(h, c)| *h == handle && (breach || assembly(&c.name) == Some(Assembly::Crate)))
    }

    /// Only dependent pieces fail with the struck member. A further wall
    /// blocking the actual capsule is resolved by another sweep in sim.rs.
    fn unsupported(
        &self,
        source: &str,
        group: Assembly,
        impact: Vec3,
        ram: bool,
    ) -> Option<ColliderHandle> {
        let handle = |name: &str| {
            self.intact
                .iter()
                .find_map(|(h, c)| (c.name == name).then_some(*h))
        };
        match group {
            Assembly::Crate if source == "CrateEastA" => handle("CrateEastB"),
            Assembly::HouseWall => {
                let walls = self
                    .intact
                    .iter()
                    .filter(|(_, c)| assembly(&c.name) == Some(Assembly::HouseWall))
                    .count();
                if walls <= 3 {
                    handle("BreachHouseRoof")
                } else {
                    None
                }
            }
            Assembly::HouseRoof if ram => self
                .intact
                .iter()
                .filter(|(_, c)| {
                    assembly(&c.name) == Some(Assembly::HouseWall)
                        && c.horizontal_gap(impact).length() < 0.3
                })
                .min_by(|(_, a), (_, b)| {
                    a.horizontal_gap(impact)
                        .length_squared()
                        .total_cmp(&b.horizontal_gap(impact).length_squared())
                })
                .map(|(h, _)| *h),
            Assembly::MillBay(bay)
                if bay == 2
                    || (bay == 1 && handle("FoundryNorthBay3").is_none())
                    || (bay == 3 && handle("FoundryNorthBay1").is_none()) =>
            {
                handle("FoundryBalcony")
            }
            _ => None,
        }
    }
}

impl HeadlessSimulation {
    /// Seconds to structural contact at the piloted Sapper's current speed,
    /// up to the 0.6 s wind-up. Cast above the step band so gentle slopes do
    /// not occlude the probe. An intervening solid cancels anticipation.
    pub fn time_to_breach(&self) -> Option<f32> {
        let frame = self.active_frame()?;
        let velocity = frame.velocity.with_y(0.);
        if frame.kind != FrameModelKind::IronwallSapper
            || !self.cover_enabled()
            || velocity.length_squared() <= 0.01
        {
            return None;
        }
        let ft = &self.frame_tuning;
        let lift = routing::FRAME_STEP * 0.5;
        let body = Capsule::new_y((ft.capsule_half_height - lift).max(0.), ft.capsule_radius);
        let center = frame.position + Vec3::Y * (ft.capsule_half_height + ft.capsule_radius + lift);
        let pose = Pose::from_translation(Vector::new(center.x, center.y, center.z));
        let dispatcher = DefaultQueryDispatcher;
        let mut options = rapier3d::parry::query::ShapeCastOptions::with_max_time_of_impact(0.6);
        options.target_distance = 0.04;
        let (handle, hit) = self.query_pipeline(&dispatcher).cast_shape(
            &pose,
            Vector::new(velocity.x, 0., velocity.z),
            &body,
            options,
        )?;
        if hit
            .normal1
            .dot(Vector::new(velocity.x, 0., velocity.z).normalize())
            >= -MIN_RAM_ALIGNMENT
        {
            return None;
        }
        self.cover
            .intact
            .iter()
            .any(|(h, piece)| *h == handle && assembly(&piece.name) != Some(Assembly::Crate))
            .then_some(hit.time_of_impact)
    }

    /// Removed solids since scene load. Each collapse lists the piece struck
    /// first, followed by the parts that came down with it.
    pub fn broken_cover(&self) -> &[BrokenCover] {
        &self.cover.broken
    }

    pub(super) fn cover_enabled(&self) -> bool {
        // Only solo Skirmish owns the full state. Network sessions do not
        // replicate world destruction and must retain identical collision.
        !self.cover.intact.is_empty()
            && !self
                .skirmish
                .as_ref()
                .is_some_and(|d| d.multiplayer_managed)
    }

    pub(super) fn break_cover(
        &mut self,
        handle: ColliderHandle,
        impact: Vec3,
        direction: Vec3,
        ram: bool,
    ) -> bool {
        let Some(index) = self.cover.intact.iter().position(|(h, _)| *h == handle) else {
            return false;
        };
        if !self.cover_enabled() {
            return false;
        }
        let source = &self.cover.intact[index].1.name;
        let group = assembly(source).expect("registered cover");
        let dependent = self.cover.unsupported(source, group, impact, ram);
        self.cover.rail_hits = None;
        self.cover.intact.swap(0, index);
        let first = self.cover.broken.len();
        let mut i = 0;
        while i < self.cover.intact.len() {
            let (h, c) = &self.cover.intact[i];
            let falls_with_hit = match (group, assembly(&c.name)) {
                // The two end spans rest on piers. The suspended center
                // needs both ends. Its loss alone leaves both ends standing.
                (Assembly::Bridge(struck), Some(Assembly::Bridge(span))) => {
                    struck == span || span == 1
                }
                _ => dependent == Some(*h),
            };
            if *h != handle && !falls_with_hit {
                i += 1;
                continue;
            }
            let (h, mut c) = self.cover.intact.remove(i);
            self.physics.colliders.remove(
                h,
                &mut self.physics.islands,
                &mut self.physics.bodies,
                &mut self.physics.soft_bodies,
                true,
            );
            self.static_colliders.retain(|&solid| solid != h);
            c.impact = impact;
            c.direction = direction;
            self.cover.broken.push(c);
        }
        if group != Assembly::Crate {
            self.on_collapse(first);
        }
        // QueryPipeline ignores removed handles immediately. Do not advance
        // debris physics a second tick just to rebuild the navigation graph.
        self.rebuild_obstacles();
        true
    }

    fn on_collapse(&mut self, first: usize) {
        let pieces = &self.cover.broken[first..];
        self.grapple_anchors.retain(|anchor| {
            !pieces.iter().any(|piece| {
                matches!(
                    (piece.name.as_str(), anchor.name.as_str()),
                    ("FoundryChimney", "Anchor_MillChimney")
                        | ("FoundryBalcony", "Anchor_MillBalcony")
                )
            })
        });
        // Gravity must wake sleeping Chassis standing on a removed support.
        for frame in &mut self.frames {
            if pieces.iter().any(|p| {
                p.horizontal_gap(frame.position).length() < self.frame_tuning.capsule_radius
            }) {
                frame.grounded = false;
            }
        }
        let Some(director) = &mut self.skirmish else {
            return;
        };
        for bot in director.infantry.iter_mut().filter(|bot| bot.snap.alive) {
            let pos = bot.snap.position;
            let Some(piece) = pieces.iter().min_by(|a, b| {
                a.horizontal_gap(pos)
                    .length_squared()
                    .total_cmp(&b.horizontal_gap(pos).length_squared())
            }) else {
                continue;
            };
            let gap = piece.horizontal_gap(pos);
            if gap.length_squared() > 7.0f32.powi(2) {
                continue;
            }
            // Stagger the response so nearby squads disperse along different
            // paths, then return to their assigned Capture Point.
            let away = gap.normalize_or((pos - piece.impact).with_y(0.).normalize_or(Vec3::X));
            let jitter = (bot.snap.id as f32 * 2.4).sin();
            let remaining = 1.12 + 0.22 * jitter;
            bot.scatter = Some(Scatter {
                direction: Quat::from_rotation_y(jitter * 0.61) * away,
                remaining,
                fall_speed: 0.,
            });
            bot.fire_cooldown = bot.fire_cooldown.max(remaining + 0.3);
        }
    }

    pub(super) fn frame_shot_breaks_cover(
        &mut self,
        muzzle: Vec3,
        direction: Vec3,
        distance: f32,
        weapon: FrameWeaponKind,
    ) -> bool {
        if !self.cover_enabled() {
            return false;
        }
        // Resolve only the first solid on the shot's actual trajectory.
        let dispatcher = DefaultQueryDispatcher;
        let ray = Ray::new(
            Vector::new(muzzle.x, muzzle.y, muzzle.z),
            Vector::new(direction.x, direction.y, direction.z),
        );
        let contact = self
            .query_pipeline(&dispatcher)
            .cast_ray(&ray, distance + 0.001, true);
        let previous = self.cover.rail_hits.take();
        let Some((handle, time)) = contact else {
            return false;
        };
        if !self
            .cover
            .can_break(handle, weapon == FrameWeaponKind::FoundryBreachCannon)
        {
            if !self.cover.can_break(handle, true)
                || !matches!(
                    weapon,
                    FrameWeaponKind::FrameRailMusket
                        | FrameWeaponKind::LonghunterHeavyRailgun
                        | FrameWeaponKind::ArbalestLinearCannon
                )
            {
                return false;
            }
            let count = previous
                .filter(|(h, _)| *h == handle)
                .map_or(1, |(_, n)| n + 1);
            if count < 3 {
                self.cover.rail_hits = Some((handle, count));
                return true;
            }
        }
        self.break_cover(handle, muzzle + direction * time, direction, false)
    }
}
