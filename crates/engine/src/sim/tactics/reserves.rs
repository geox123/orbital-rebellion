//! Replace a lost assault pair from a guarded objective. The garrison
//! stays on its own orders and the reserve uses ordinary movement and fire.
use super::*;

impl HeadlessSimulation {
    pub(super) fn armed_bot(&self, bot: &BotFrameState) -> Option<usize> {
        let i = self.frames.iter().position(|f| f.id == bot.frame_id)?;
        let frame = &self.frames[i];
        let combat = &self.frame_combats[i];
        (!combat.downed
            && !frame.occupied_by_pilot
            && !self.knox_controls_frame(frame.id)
            && frame.power != ChassisPowerState::Inert
            && combat.primary_weapon.is_some()
            && !combat.limb(LimbSocket::RightArm).severed)
            .then_some(i)
    }

    pub(super) fn assault_reserve(
        &self,
        d: &SectorDirector,
        pilot: Vec3,
        base: CapturePointId,
        target: CapturePointId,
        patrol: CapturePointId,
    ) -> Option<u32> {
        let ally = d.config.pilot_faction;
        let column = d.bot_frames.iter().filter(|b| b.faction != ally).skip(2);

        let guarded = |id, rank, bot: &BotFrameState| {
            let Some(zone) = d.zones.iter().find(|z| z.id == id) else {
                return false;
            };
            let inside = |pos| zone.contains(pos) && zone.within_capture_height(pos);
            if zone.owner != Some(bot.faction)
                || (!d.pilot_downed && inside(pilot))
                || self
                    .frames
                    .iter()
                    .enumerate()
                    .any(|(i, f)| inside(f.position) && self.bot_enemy(d, bot, i))
            {
                return false;
            }
            // Troops passing through or waiting to respawn cannot hold the post.
            let mut guards = 0;
            for rifle in &d.infantry {
                let s = &rifle.snap;
                if !s.alive || !zone.contains(s.position) {
                    continue;
                }
                if s.faction == ally {
                    return false;
                }
                if rifle
                    .squad_id()
                    .is_some_and(|row| assault_rank(s.faction, row) == rank)
                {
                    guards += 1;
                }
            }
            guards >= 3
        };

        let mut candidate = None;
        for (slot, bot) in column.enumerate() {
            let Some(i) = self.armed_bot(bot) else {
                continue;
            };
            if !self.can_support(i)
                || !guarded(base, 3, bot)
                || (slot == 0 && !guarded(patrol, 2, bot))
            {
                continue;
            }
            // Keep the same route through temporary jumps and dodges. The
            // patrol has first refusal only when starting a new deployment.
            if bot.objective == target {
                return Some(bot.frame_id);
            }
            // After a recall, sit out the next decision even if a raider leaves.
            let rested = bot
                .reassigned
                .is_none_or(|tick| d.ai_tick_counter.saturating_sub(tick) >= 2 * REASSESS_TICKS);
            if candidate.is_none() && rested && self.available_frame(bot).is_some() {
                candidate = Some(bot.frame_id);
            }
        }
        candidate.filter(|_| {
            d.infantry
                .iter()
                .filter(|rifle| {
                    let s = &rifle.snap;
                    s.faction != ally
                        && s.alive
                        && rifle
                            .squad_id()
                            .is_some_and(|row| assault_rank(s.faction, row) < 2)
                })
                .take(2)
                .count()
                == 2
        })
    }
}
