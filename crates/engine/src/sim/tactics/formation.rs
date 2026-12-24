//! A successful shot opens a short opportunity for a teammate to move.
//! A shared position is a hint. Every shot still originates at the weapon.
use super::*;

const SUPPORT_TICKS: u64 = 150;
const BREAK_CONTACT: f32 = 0.38;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Contact {
    enemy: u32,
    point: Vec3,
    tick: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Role {
    Cover(u32),
    Flank(u32),
    Withdraw,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Order {
    role: Role,
    objective: CapturePointId,
    post: Vec3,
    target: Option<u32>,
    aim: Vec3,
    until: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Formation {
    order: Option<Order>,
    last_hit: Option<Contact>,
    under_fire: Option<(u64, Vec3)>,
    ready_at: u64,
}

impl Formation {
    pub(crate) fn busy(&self) -> bool {
        self.order.is_some()
    }

    pub(super) fn report(&mut self, enemy: u32, point: Vec3, tick: u64) {
        let contact = Contact { enemy, point, tick };
        self.last_hit = Some(contact);
        if let Some(order) = &mut self.order
            && order.target == Some(enemy)
        {
            order.aim = point;
        }
    }

    pub(super) fn struck(&mut self, tick: u64, origin: Vec3) {
        // Preserve the first reaction deadline under sustained automatic fire.
        if self.under_fire.is_none_or(|(first, _)| tick >= first + 20) {
            self.under_fire = Some((tick, origin));
        }
    }

    pub(super) fn focus(&self) -> Option<u32> {
        self.order?.target
    }

    pub(super) fn post(&self, zone: CapturePointId) -> Option<Vec3> {
        self.order.filter(|o| o.objective == zone).map(|o| o.post)
    }

    pub(super) fn aim(&self) -> Option<Vec3> {
        self.order.map(|o| o.aim)
    }

    pub(in crate::sim) fn withdrawing(&self) -> bool {
        matches!(
            self.order,
            Some(Order {
                role: Role::Withdraw,
                ..
            })
        )
    }

    pub(in crate::sim) fn partner(&self) -> Option<(u32, bool)> {
        match self.order?.role {
            Role::Cover(id) => Some((id, false)),
            Role::Flank(id) => Some((id, true)),
            Role::Withdraw => None,
        }
    }
}

impl BotFrameState {
    fn set_post(&mut self, order: Option<Order>, ready_at: u64) {
        self.coordination.order = order;
        self.coordination.ready_at = ready_at;
        self.path_timer = 0.;
        self.path.clear();
    }
}
impl HeadlessSimulation {
    pub(super) fn available_frame(&self, bot: &BotFrameState) -> Option<usize> {
        let id = bot.frame_id;
        let i = self.frames.iter().position(|f| f.id == id)?;
        let f = &self.frames[i];
        let c = &self.frame_combats[i];
        (!c.downed
            && !f.occupied_by_pilot
            && f.power != ChassisPowerState::Inert
            && !self.knox_controls_frame(id)
            && self.stagger(id) <= 0.
            && !bot.evasion.committed()
            && self.bot_melee_pose(id).is_none()
            && f.grounded
            && f.lift_hold == 0.)
            .then_some(i)
    }

    pub(super) fn can_support(&self, i: usize) -> bool {
        let combat = &self.frame_combats[i];
        let f = self.frames[i];
        combat.primary_weapon.is_some()
            && !combat.limb(LimbSocket::RightArm).severed
            && f.hull > BREAK_CONTACT * f.max_hull
    }

    fn formation_enemy(&self, d: &SectorDirector, bot: &BotFrameState, id: u32) -> bool {
        self.frames
            .iter()
            .position(|f| f.id == id)
            .is_some_and(|i| self.bot_enemy(d, bot, i))
    }

    fn valid_post(&self, d: &SectorDirector, bot: &BotFrameState, order: Order) -> bool {
        if self.tick >= order.until || order.objective != bot.objective {
            return false;
        }
        let Some(i) = self.available_frame(bot) else {
            return false;
        };
        if order.role == Role::Withdraw {
            return true;
        }
        let Some((mate, _)) = bot.coordination.partner() else {
            return false;
        };
        let Some(other) = d.bot_frames.iter().find(|b| b.frame_id == mate) else {
            return false;
        };
        self.can_support(i)
            && other.objective == bot.objective
            && other
                .coordination
                .partner()
                .is_some_and(|(id, _)| id == bot.frame_id)
            && self
                .available_frame(other)
                .is_some_and(|j| self.can_support(j))
            && order
                .target
                .is_some_and(|target| self.formation_enemy(d, bot, target))
    }

    pub(in crate::sim) fn plan_formations(&self, d: &mut SectorDirector) {
        if !d.concord() || d.scripted_objective.is_some() || d.outcome != MatchOutcome::InProgress {
            for b in &mut d.bot_frames {
                if b.coordination.busy() {
                    b.set_post(None, 0);
                }
                b.coordination = Formation::default();
            }
            return;
        }
        for idx in 0..d.bot_frames.len() {
            let b = &d.bot_frames[idx];
            if let Some(o) = b.coordination.order
                && !self.valid_post(d, b, o)
            {
                d.bot_frames[idx].set_post(None, self.tick + 100);
            }
        }
        // Stagger the searches. Steering and weapon checks still run at 60 Hz.
        for idx in 0..d.bot_frames.len() {
            let b = &d.bot_frames[idx];
            if !(self.tick + u64::from(b.frame_id)).is_multiple_of(6)
                || b.coordination.busy()
                || b.escort.active()
            {
                continue;
            }
            let Some(i) = self.available_frame(b) else {
                continue;
            };
            if !self.can_support(i) {
                self.try_withdraw(d, idx, i);
            } else if self.tick >= b.coordination.ready_at
                && let Some(hit) = b.coordination.last_hit
                && self.tick <= hit.tick + 24
            {
                self.try_pair(d, idx, i, hit);
            }
        }
    }

    fn try_pair(&self, d: &mut SectorDirector, idx: usize, i: usize, hit: Contact) {
        let shooter = &d.bot_frames[idx];
        if !self.formation_enemy(d, shooter, hit.enemy) {
            return;
        }
        let objective = shooter.objective;
        let Some(zone) = d.zones.iter().find(|z| z.id == objective) else {
            return;
        };
        let pos = self.frames[i].position;
        // Do not pin a unit in the open halfway through its assigned advance.
        if !d
            .frame_post(idx)
            .is_some_and(|(post, stop)| (pos - post).with_y(0.).length() <= stop + 0.5)
        {
            return;
        }
        let to_anchor = (pos - hit.point).with_y(0.);
        if !zone.contains(pos) || to_anchor.length_squared() < 12. * 12. {
            return;
        }
        let bearing = to_anchor.normalize();
        let mut best = None;
        let mut top = 0.;
        for (j, b) in d.bot_frames.iter().enumerate() {
            if j == idx
                || b.faction != shooter.faction
                || b.objective != objective
                || b.coordination.busy()
                || self.tick < b.coordination.ready_at
                || b.escort.active()
            {
                continue;
            }
            let Some(wing) = self.available_frame(b) else {
                continue;
            };
            let start = self.frames[wing].position;
            if !self.can_support(wing)
                || !zone.contains(start)
                || pos.distance_squared(start) > 28. * 28.
            {
                continue;
            }
            let radial = (start - hit.point).with_y(0.);
            if radial.length_squared() < 11. * 11. {
                continue;
            }
            let away = radial.normalize();
            let side = Vec3::Y.cross(away);
            let initial = bearing.dot(away);
            // The anchor holds its firing lane while the mover widens the angle.
            for (across, forward) in [
                (9., 4.),
                (-9., 4.),
                (6., 6.),
                (-6., 6.),
                (5., 0.),
                (-5., 0.),
            ] {
                let offset = side * across - away * forward;
                let post = start + offset;
                let new_ray = (post - hit.point).with_y(0.);
                let separation = (post - pos).with_y(0.).length_squared();
                if !zone.contains(post)
                    || separation < 12. * 12.
                    || new_ray.length_squared() < 9. * 9.
                    || post.distance_squared(hit.point) > RANGE * RANGE
                {
                    continue;
                }
                let gain = initial - bearing.dot(new_ray.normalize());
                let score = gain
                    + if matches!(
                        b.kind,
                        FrameModelKind::RangerCourier | FrameModelKind::Spectre
                    ) {
                        0.05
                    } else {
                        0.
                    };
                if gain < 0.045
                    || score <= top
                    || !self.clear_escape(wing, offset.normalize(), offset.length(), 0.)
                {
                    continue;
                }
                let shoulder = post + Vec3::Y * 5.;
                let target = hit.point - shoulder;
                let (_, contact) = self.raycast_combat_targets(
                    shoulder,
                    target.normalize(),
                    target.length(),
                    Some(b.frame_id),
                );
                if !matches!(contact,Some(CombatHitTarget::FrameLimb {frame_id,..}) if frame_id == hit.enemy)
                {
                    continue;
                }
                top = score;
                best = Some((j, post));
            }
        }
        if let Some((j, post)) = best {
            let cover = Order {
                role: Role::Cover(d.bot_frames[j].frame_id),
                objective,
                post: pos,
                target: Some(hit.enemy),
                aim: hit.point,
                until: self.tick + SUPPORT_TICKS,
            };
            let flank = Order {
                role: Role::Flank(shooter.frame_id),
                post,
                ..cover
            };
            d.bot_frames[idx].set_post(Some(cover), cover.until);
            d.bot_frames[j].set_post(Some(flank), flank.until);
        }
    }

    fn try_withdraw(&self, d: &mut SectorDirector, idx: usize, i: usize) {
        let bot = &mut d.bot_frames[idx];
        let Some((tick, point)) = bot.coordination.under_fire else {
            return;
        };
        if self.tick < tick + 14 || self.tick > tick + 125 || self.tick < bot.coordination.ready_at
        {
            return;
        }
        let pos = self.frames[i].position;
        let Some(zone) = d.zones.iter().find(|z| z.id == bot.objective) else {
            return;
        };
        let Some(away) = (pos - point).with_y(0.).try_normalize() else {
            return;
        };
        let side = Vec3::Y.cross(away);
        let mut best = None;
        let mut top = 0.;
        // Prefer breaking the shooter's sightline while staying near our order.
        for (back, across) in [(7., 0.), (5., 5.), (5., -5.), (2., 7.), (2., -7.)] {
            let offset = away * back + side * across;
            let post = pos + offset;
            if (post - zone.position).with_y(0.).length() > zone.radius + 6.
                || !self.clear_escape(i, offset.normalize(), offset.length(), 0.)
            {
                continue;
            }
            let delta = post + Vec3::Y * 3.5 - point;
            let dir = delta.normalize();
            let ray = Ray::new(
                Vector::new(point.x, point.y, point.z),
                Vector::new(dir.x, dir.y, dir.z),
            );
            let hidden = self
                .environment_query_pipeline(&DefaultQueryDispatcher)
                .cast_ray(&ray, delta.length(), true)
                .is_some();
            let score =
                back + if hidden { 15. } else { 0. } + if zone.contains(post) { 4. } else { 0. };
            if score > top {
                top = score;
                best = Some(post);
            }
        }
        bot.coordination.under_fire = None;
        if let Some(post) = best {
            let order = Order {
                role: Role::Withdraw,
                objective: bot.objective,
                post,
                target: None,
                aim: point,
                until: self.tick + SUPPORT_TICKS,
            };
            bot.set_post(Some(order), order.until);
        }
    }
}
