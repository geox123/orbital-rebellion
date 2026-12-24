//! Measure actual Spectre launches in full-roster Concord Valley battles.
//! The Pilot stands still and sends one order. No combatants are relocated.
use orbital_rebellion_engine::{
    CapturePointId, FIXED_DT, Faction, FrameEvent, FrameModelKind, HeadlessSimulation, PilotInput,
    TacticalCommand::OrderSquadObjective,
};

#[derive(Default)]
struct Flight {
    launch: usize,
    floor: f32,
    rise: f32,
    hits: usize,
    post: bool,
}

pub(super) fn series(deploy: impl Fn(Faction) -> HeadlessSimulation) {
    println!("Full rosters, stationary Pilot, 60 s or match end. Times are ticks at 60 Hz.");
    println!("Pilot | Order | Delay | Launch | Action | Rise (m) | Hits | End");
    for team in [Faction::ContinentalMilitia, Faction::OrbitalCrown] {
        for goal in CapturePointId::ALL {
            for delay in [0, 300] {
                let mut sim = deploy(team);
                let id = sim
                    .bot_frames_snapshot()
                    .into_iter()
                    .find(|f| f.2 == FrameModelKind::Spectre)
                    .unwrap()
                    .0;
                let tag = format!("{team:?} | {goal:?} | {delay}");
                let mut flight = None;
                let mut previous = 0.;
                let mut launches = 0;
                for tick in 1..=60 * 60 {
                    if tick == delay + 1 {
                        sim.issue_tactical_command(OrderSquadObjective(goal));
                    }
                    sim.step(PilotInput::default(), FIXED_DT);
                    if sim.squad_report().is_none() {
                        break;
                    }
                    let frame = sim.frames().into_iter().find(|f| f.id == id).unwrap();
                    let events = sim.drain_frame_events();
                    if frame.hop_cooldown > previous && frame.hop_cooldown >= 6.9 {
                        // A lateral response starts with a ThrusterHopped event.
                        // A stationary rise commits one tick before takeoff.
                        let post = !events.iter().any(|e| {
                            matches!(
                                e, FrameEvent::ThrusterHopped { frame_id } if *frame_id == id
                            )
                        });
                        launches += 1;
                        flight = Some(Flight {
                            launch: tick,
                            floor: frame.position.y,
                            post,
                            ..Default::default()
                        });
                    }
                    previous = frame.hop_cooldown;
                    let Some(f) = flight.as_mut() else { continue };
                    f.rise = f.rise.max(frame.position.y - f.floor);
                    if let Some((Some(_), muzzle, false)) = sim.frame_primary_weapon_info(id) {
                        f.hits += sim
                            .active_tracers()
                            .iter()
                            .filter(|t| {
                                t.age == FIXED_DT
                                    && t.hit_target
                                    && t.start.distance_squared(muzzle) < 0.0001
                            })
                            .count();
                    }
                    if tick > f.launch && frame.grounded {
                        f.report(&tag, &tick.to_string());
                        flight = None;
                    }
                }
                if let Some(f) = flight {
                    f.report(&tag, "incomplete");
                }
                if launches == 0 {
                    println!("{tag} | - | no lift | - | - | -");
                }
            }
        }
    }
}

impl Flight {
    fn report(&self, tag: &str, end: &str) {
        let action = if self.post { "overwatch" } else { "evasion" };
        println!(
            "{tag} | {} | {action} | {:.2} | {} | {end}",
            self.launch, self.rise, self.hits
        );
    }
}
