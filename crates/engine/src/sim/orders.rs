//! Local feedback for the Pilot's zone order. Count the units taking part
//! in capture, including reinforcements as they return to the Sector.
use super::{ChassisPowerState, HeadlessSimulation, MatchOutcome, SectorDirector};
use crate::FrameModelKind;
use crate::scene::CapturePointId;

#[cfg(test)]
mod tests;

/// A current friendly action at the selected objective.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SquadAction {
    Escort(FrameModelKind),
    Supporting {
        cover: FrameModelKind,
        flank: FrameModelKind,
    },
    Withdraw(FrameModelKind),
    Melee(FrameModelKind),
}

/// Current strength and physical presence at the selected objective.
/// Infantry and Frame counts exclude the Pilot and Knox.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SquadReport {
    pub zone: CapturePointId,
    /// False while squads are still acting on their opening assignments.
    pub ordered: bool,
    pub alive: usize,
    pub in_zone: usize,
    pub frames: usize,
    pub frames_in_zone: usize,
    /// Enemy Infantry and Frames within the capture radius.
    pub hostiles: usize,
    pub action: Option<SquadAction>,
}

impl SectorDirector {
    pub(crate) fn order_squad(&mut self, zone: CapturePointId) {
        self.ordered_objective = zone;
        self.squad_ordered = true;
        let ally = self.config.pilot_faction;
        // Preserve each current route on a repeated local command. The host
        // continues to invalidate every route when it receives an order.
        for bot in &mut self.infantry {
            if bot.snap.faction == ally && (self.multiplayer_managed || bot.snap.objective != zone)
            {
                bot.snap.objective = zone;
                bot.reset_route();
            }
        }
        for bot in &mut self.bot_frames {
            if bot.faction == ally && (self.multiplayer_managed || bot.objective != zone) {
                bot.redirect(zone, self.ai_tick_counter);
            }
        }
    }
}

impl HeadlessSimulation {
    /// Report the solo Concord Valley squad without cloning a full snapshot.
    pub fn squad_report(&self) -> Option<SquadReport> {
        let director = self.skirmish.as_ref()?;
        if !director.concord() || director.outcome != MatchOutcome::InProgress {
            return None;
        }
        let zone = director
            .zones
            .iter()
            .find(|z| z.id == director.ordered_objective)?;
        let ally = director.config.pilot_faction;
        let mut report = SquadReport {
            zone: zone.id,
            ordered: director.squad_ordered,
            alive: 0,
            in_zone: 0,
            frames: 0,
            frames_in_zone: 0,
            hostiles: 0,
            action: None,
        };
        for bot in &director.infantry {
            if !bot.snap.alive {
                continue;
            }
            let inside = usize::from(zone.contains(bot.snap.position));
            if bot.snap.faction == ally {
                report.alive += 1;
                report.in_zone += inside;
            } else {
                report.hostiles += inside;
            }
        }
        for bot in &director.bot_frames {
            let Some(idx) = self.frames.iter().position(|f| f.id == bot.frame_id) else {
                continue;
            };
            let frame = &self.frames[idx];
            if self.frame_combats[idx].downed
                || frame.occupied_by_pilot
                || self.knox_controls_frame(frame.id)
                || frame.power == ChassisPowerState::Inert
            {
                continue;
            }
            let inside = usize::from(
                zone.contains(frame.position) && zone.within_capture_height(frame.position),
            );
            if bot.faction == ally {
                report.frames += 1;
                report.frames_in_zone += inside;
                if report.ordered
                    && bot.objective == report.zone
                    && director.scripted_objective.is_none()
                {
                    if self.bot_melee_pose(frame.id).is_some() {
                        report.action = Some(SquadAction::Melee(frame.kind));
                    } else if bot.coordination.withdrawing()
                        && !matches!(report.action, Some(SquadAction::Melee(_)))
                    {
                        report.action = Some(SquadAction::Withdraw(frame.kind));
                    } else if report.action.is_none() {
                        if let Some((mate, false)) = bot.coordination.partner()
                            && let Some(partner) =
                                director.bot_frames.iter().find(|b| b.frame_id == mate)
                            && partner.objective == report.zone
                            && self
                                .frame_combats
                                .iter()
                                .any(|c| c.frame_id == mate && !c.downed)
                        {
                            report.action = Some(SquadAction::Supporting {
                                cover: bot.kind,
                                flank: partner.kind,
                            });
                        } else if bot.escort.active()
                            && super::raised_shield(&self.frame_combats[idx])
                            && frame.grounded
                        {
                            report.action = Some(SquadAction::Escort(bot.kind));
                        }
                    }
                }
            } else {
                report.hostiles += inside;
            }
        }
        Some(report)
    }
}
