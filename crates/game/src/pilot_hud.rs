//! The combat overlay is drawn in logical coordinates. Keep aim, projected
//! markers and interaction hints in the game layer, underneath pause and refit.
use super::ActiveSector;
use egui::{Align2, Color32 as Color, FontId, Painter, Pos2, Rect, Shape, Stroke, vec2};
use glam::{Mat4, Vec3};
use orbital_rebellion_engine::{
    ArmSide, CameraMode, ChassisPowerState, DroppedFrameWeaponSnapshot, DroppedWeaponSnapshot,
    Faction, FrameCombatSnapshot, FrameSnapshot, FrameTuning, KnoxBarkEvent, KnoxCoreState,
    KnoxSnapshot, LimbSocket, NetCoreOwnership, PILOT_MAX_HEALTH, PilotSnapshot, PlayerNetState,
    SeveredLimbDebrisSnapshot, SkirmishSnapshot, TraversalState, WeaponSpec,
};

pub(super) struct HudParams<'a> {
    pub(super) snap: PilotSnapshot,
    pub(super) weapon_spec: &'a WeaponSpec,
    pub(super) nearby_pickup: Option<&'a DroppedWeaponSnapshot>,
    pub(super) active_frame: Option<&'a FrameSnapshot>,
    pub(super) active_combat: Option<&'a FrameCombatSnapshot>,
    pub(super) nearby_frame: Option<&'a FrameSnapshot>,
    pub(super) nearby_frame_weapon: Option<&'a DroppedFrameWeaponSnapshot>,
    pub(super) nearby_debris: Option<&'a SeveredLimbDebrisSnapshot>,
    pub(super) knox: &'a KnoxSnapshot,
    pub(super) active_bark: Option<&'a KnoxBarkEvent>,
    pub(super) hit_marker: bool,
    pub(super) kill_marker: bool,
    pub(super) fps: f32,
    pub(super) cursor_captured: bool,
    pub(super) view_proj: Mat4,
    pub(super) grapple_hint: Option<Vec3>,
    pub(super) time_sec: f32,
    pub(super) frame_tuning: &'a FrameTuning,
    pub(super) skirmish: Option<&'a SkirmishSnapshot>,
    pub(super) orders: Option<crate::millrace::Orders>,
    pub(super) squad: Option<orbital_rebellion_engine::SquadReport>,
    pub(super) squad_camera: bool,
    pub(super) local_player: Option<&'a PlayerNetState>,
    pub(super) frames: &'a [FrameSnapshot],
    pub(super) sector: ActiveSector,
    pub(super) story: bool,
    pub(super) show_help: bool,
    pub(super) melee: Option<orbital_rebellion_engine::MeleePose>,
    pub(super) belt: Option<(u32, f32)>,
    pub(super) solo: bool,
    pub(super) yard: bool,
    pub(super) broken: usize,
}

const CYAN: Color = Color::from_rgb(129, 231, 237);
const GOLD: Color = Color::from_rgb(251, 197, 109);
const WHITE: Color = Color::from_rgb(247, 244, 231);
const GREY: Color = Color::from_rgb(183, 203, 211);
const RED: Color = Color::from_rgb(255, 110, 88);
const INK: Color = Color::from_rgb(11, 18, 25);

struct Hud<'a> {
    p: &'a Painter,
    screen: Rect,
    scale: f32,
    w: f32,
    h: f32,
}

impl Hud<'_> {
    fn pos(&self, x: f32, y: f32) -> Pos2 {
        self.screen.min + vec2(x, y) * self.scale
    }

    fn bar(&self, x: f32, y: f32, w: f32, h: f32, col: Color) {
        self.p.rect_filled(
            Rect::from_min_size(self.pos(x, y), vec2(w, h) * self.scale),
            0.0,
            col,
        );
    }

    fn line(&self, from: (f32, f32), to: (f32, f32), width: f32, col: Color) {
        self.p.line_segment(
            [self.pos(from.0, from.1), self.pos(to.0, to.1)],
            Stroke::new(width * self.scale, col),
        );
    }

    fn panel(&self, x: f32, y: f32, w: f32, h: f32, accent: Color) {
        let corners = [
            (0., 0.),
            (w - 8., 0.),
            (w, 8.),
            (w, h),
            (8., h),
            (0., h - 8.),
        ];
        self.p.add(Shape::convex_polygon(
            corners.map(|(dx, dy)| self.pos(x + dx, y + dy)).to_vec(),
            Color::from_rgba_unmultiplied(9, 17, 25, 207),
            Stroke::new(0.85 * self.scale, accent.gamma_multiply(0.59)),
        ));
        self.bar(x, y, 27., 1.5, accent);
    }

    fn text(&self, x: f32, y: f32, align: Align2, text: impl ToString, size: f32, col: Color) {
        let font = if size >= 13.0 {
            FontId::new(size * self.scale, egui::FontFamily::Name("Display".into()))
        } else {
            FontId::proportional(size * self.scale)
        };
        self.p.text(self.pos(x, y), align, text, font, col);
    }

    fn project(&self, params: &HudParams<'_>, world: Vec3) -> Option<(f32, f32)> {
        let clip = params.view_proj * world.extend(1.0);
        if clip.w <= 0.1 || clip.z < 0.0 || clip.z > clip.w {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        Some(((ndc.x + 1.0) * self.w * 0.5, (1.0 - ndc.y) * self.h * 0.5))
    }

    fn reticle(&self, hud: &HudParams<'_>) {
        let (mut x, mut y) = (self.w * 0.5, self.h * 0.5);
        if hud.active_combat.is_some_and(|c| c.optics_comms_degraded) {
            x += (hud.time_sec * 37.0).sin() * 3.5;
            y += (hud.time_sec * 29.0).cos() * 2.5;
        }
        let frame = hud.active_frame.is_some();
        let spread = if frame {
            18.
        } else {
            9. + hud.snap.weapon.recoil_kick * 65.
        };
        for (width, col) in [(3.0, INK.gamma_multiply(0.71)), (1.25, WHITE)] {
            let tail = if frame { 16. } else { 10. };
            for (dx, dy) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                self.line(
                    (x + dx * spread, y + dy * spread),
                    (x + dx * (spread + tail), y + dy * (spread + tail)),
                    width,
                    col,
                );
            }
            if frame {
                for sx in [-1., 1.] {
                    for sy in [-1., 1.] {
                        let arc = (0..=9)
                            .map(|i| {
                                let theta = 0.2 + i as f32 * 0.116;
                                self.pos(x + theta.cos() * sx * 20., y + theta.sin() * sy * 20.)
                            })
                            .collect::<Vec<_>>();
                        self.p
                            .add(Shape::line(arc, Stroke::new(width * self.scale, col)));
                    }
                }
            }
        }
        self.p.circle_filled(self.pos(x, y), 2.5 * self.scale, INK);
        self.p
            .circle_filled(self.pos(x, y), 1.45 * self.scale, WHITE);
        if hud.hit_marker || hud.kill_marker {
            for dx in [-1., 1.] {
                for dy in [-1., 1.] {
                    self.line(
                        (x + dx * 5., y + dy * 5.),
                        (x + dx * 12., y + dy * 12.),
                        2.4,
                        if hud.kill_marker { RED } else { GOLD },
                    );
                }
            }
        }
        if let Some(target) = hud.snap.grapple_target {
            if let Some(dest) = self.project(hud, target) {
                for (width, col) in [(4., INK), (2., GOLD)] {
                    self.p
                        .circle_filled(self.pos(dest.0, dest.1), width * self.scale * 1.75, col);
                }
            }
        } else if let Some(hint) = hud.grapple_hint
            && let Some((tx, ty)) = self.project(hud, hint)
        {
            let points = [(0., -10.), (10., 0.), (0., 10.), (-10., 0.)]
                .map(|(u, v)| self.pos(tx + u, ty + v));
            self.p.add(Shape::convex_polygon(
                points.to_vec(),
                INK.gamma_multiply(0.55),
                Stroke::new(1.6 * self.scale, GOLD),
            ));
            self.p
                .circle_filled(self.pos(tx, ty), 2.0 * self.scale, GOLD);
            self.bar(tx - 54., ty + 14., 108., 17., INK.gamma_multiply(0.77));
            self.text(
                tx,
                ty + 22.,
                Align2::CENTER_CENTER,
                "F / RMB   GRAPPLE",
                10.8,
                GOLD,
            );
        }
    }

    // Wide, feathered HUD backing keeps the scene visible at the edges.
    fn shade(&self, x: f32, y: f32, w: f32, h: f32, left: f32, right: f32) {
        let mut mesh = egui::Mesh::default();
        for (u, alpha) in [(0., 0), (left, 166), (right, 166), (1., 0)] {
            let col = Color::from_rgba_unmultiplied(9, 16, 24, alpha);
            mesh.colored_vertex(self.pos(x + w * u, y), col);
            mesh.colored_vertex(self.pos(x + w * u, y + h), col);
        }
        for i in (0..6).step_by(2) {
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i + 1, i + 3, i + 2);
        }
        self.p.add(mesh);
    }
    fn melee(&self, hud: &HudParams<'_>) {
        let x = self.w * 0.5;
        if hud.yard {
            self.shade(x - 235., 61., 470., 42., 0.14, 0.81);
            self.text(
                x,
                72.,
                Align2::CENTER_CENTER,
                format!(
                    "BREACH YARD      /      {}   BROKEN      /      T   RESET      F3   FRAMES",
                    hud.broken
                ),
                13.,
                GOLD,
            );
            let instruction = if hud.active_frame.is_none() {
                "E   Board your Frame"
            } else if hud.broken == 0 {
                "Hold F to charge    /    Release to strike the workshop"
            } else {
                "North   Brick wall      /      West   Sparring      /      South   Workshop"
            };
            self.text(x, 91., Align2::CENTER_CENTER, instruction, 12., WHITE);
        }
        if let Some((_, lift)) = hud.belt
            && let Some(frame) = hud.active_frame
        {
            let name = if frame.kind == orbital_rebellion_engine::FrameModelKind::Vanguard {
                "BOARDING AXE"
            } else {
                "SALVAGE PICK"
            };
            let action = if lift >= 1. {
                "READY"
            } else if hud.melee.is_some() {
                "DRAW"
            } else {
                "STOW"
            };
            let y = self.h * 0.5 + 101.;
            self.shade(x - 100., y - 11., 200., 26., 0.11, 0.85);
            self.text(
                x,
                y,
                Align2::CENTER_CENTER,
                format!("{name}   /   {action}"),
                12.,
                GOLD,
            );
            self.bar(x - 80., y + 10., 160. * lift, 2., GOLD);
        }
        if let Some(p) = hud.melee
            && hud.belt.is_none_or(|(_, lift)| lift >= 1.)
        {
            use orbital_rebellion_engine::MeleeKind::*;
            let label = if p.charging && p.charge >= 0.999 {
                "RELEASE"
            } else if p.charging {
                "CHARGING"
            } else {
                match p.kind {
                    Swing => "STRIKE",
                    Return => "BACKHAND",
                    Finisher => "FINISHER",
                    Bash => "SHIELD BASH",
                    Plunge => "PLUNGE",
                }
            };
            let y = self.h * 0.5 + 67.;
            let col = if p.charge >= 0.999 { GOLD } else { CYAN };
            self.shade(x - 85., y - 12., 170., 29., 0.11, 0.85);
            self.text(x, y, Align2::CENTER_CENTER, label, 13., col);
            self.bar(x - 51., y + 10., 102., 3., INK);
            self.bar(
                x - 51.,
                y + 10.,
                102. * if p.charging { p.charge } else { 1. - p.phase },
                3.,
                col,
            );
        }
    }

    fn operation(&self, hud: &HudParams<'_>, orders: &crate::millrace::Orders) {
        let cx = self.w * 0.5;
        let x = cx - 214.;
        let progress = orders.progress;
        self.panel(
            x,
            17.,
            428.,
            if progress.is_some() { 101. } else { 79. },
            GOLD,
        );
        self.text(
            x + 16.,
            34.,
            Align2::LEFT_CENTER,
            format!("MILLRACE    /    {:02}   OF   04", orders.step),
            13.,
            GOLD,
        );
        self.text(
            cx + 198.,
            36.,
            Align2::RIGHT_CENTER,
            format!("{:02}:{:02}", orders.seconds / 60, orders.seconds % 60),
            19.,
            if orders.seconds <= 30 { RED } else { WHITE },
        );
        self.text(x + 16., 56., Align2::LEFT_CENTER, orders.title, 19., WHITE);
        self.text(x + 16., 79., Align2::LEFT_CENTER, orders.hint, 14., GREY);
        if let Some((name, fraction)) = progress {
            let col = if orders.step == 3 {
                RED
            } else if name == "PAUSED" {
                GOLD
            } else {
                CYAN
            };
            self.text(x + 16., 100., Align2::LEFT_CENTER, name, 13., col);
            self.bar(x + 113., 98., 226., 5., GREY.gamma_multiply(0.32));
            self.bar(x + 113., 98., 226. * fraction, 5., col);
            self.text(
                cx + 198.,
                100.,
                Align2::RIGHT_CENTER,
                format!("{:.0}%", fraction * 100.),
                13.,
                col,
            );
        }
        if hud.show_help {
            return;
        }
        if orders.lock > 0. {
            self.panel(cx - 153., 124., 306., 35., RED);
            let cue = if orders.lock >= 0.75 {
                "LOCKED    /    DODGE NOW"
            } else {
                "INCOMING    /    HOLD RMB TO BLOCK"
            };
            self.text(cx, 139., Align2::CENTER_CENTER, cue, 14., WHITE);
            self.bar(cx - 144., 153., 288. * orders.lock, 3., RED);
        } else if let Some((name, health)) = orders.counterattack {
            self.panel(cx - 153., 124., 306., 35., RED);
            self.text(cx - 139., 139., Align2::LEFT_CENTER, name, 14., WHITE);
            self.text(
                cx + 139.,
                139.,
                Align2::RIGHT_CENTER,
                format!("CORE  {:.0}%", health * 100.),
                13.,
                RED,
            );
            self.bar(cx - 144., 153., 288. * health, 3., RED);
        }
        let Some(target) = orders.marker else { return };
        let hero = hud.active_frame.map_or(hud.snap.position, |f| f.position);
        let metres = (target - hero).with_y(0.).length().round();
        let col = if orders.escorting {
            CYAN
        } else if (orders.step == 3 || orders.counterattack.is_some()) && hud.active_frame.is_some()
        {
            RED
        } else {
            GOLD
        };
        let clip = hud.view_proj * target.extend(1.);
        let projected = self.project(hud, target);
        let (mut px, mut py) =
            projected.unwrap_or((if clip.x < 0. { 0. } else { self.w }, self.h * 0.5));
        let dx = px.clamp(63., self.w - 63.);
        let dy = py.clamp(188., self.h - 164.);
        let edge = px != dx || py != dy || projected.is_none();
        let dir = vec2(px - dx, py - dy).normalized();
        px = dx;
        py = dy;
        let center = self.pos(px, py);
        if edge {
            let side = vec2(-dir.y, dir.x);
            self.p.add(Shape::convex_polygon(
                vec![
                    center + dir * (13. * self.scale),
                    center + (side - dir) * (8. * self.scale),
                    center - (side + dir) * (8. * self.scale),
                ],
                col,
                Stroke::new(1.5 * self.scale, INK),
            ));
        } else if orders.escorting {
            for sign in [-1., 1.] {
                self.line((px + sign * 7., py - 6.), (px, py), 3.5, INK);
                self.line((px + sign * 7., py - 6.), (px, py), 2., CYAN);
            }
        } else {
            let path = [(0., -11.), (11., 0.), (0., 11.), (-11., 0.), (0., -11.)];
            for pair in path.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let line = ((px + a.0, py + a.1), (px + b.0, py + b.1));
                self.line(line.0, line.1, 4., INK);
                self.line(line.0, line.1, 1.9, col);
            }
        }
        // Leave the reticle clear as the cannon settles on the target.
        let y = py - 28.;
        self.bar(px - 27., y - 10., 54., 20., INK.gamma_multiply(0.9));
        self.text(
            px,
            y,
            Align2::CENTER_CENTER,
            if orders.escorting {
                "CREW".to_owned()
            } else {
                format!("{metres:.0} m")
            },
            14.,
            col,
        );
    }

    fn navigation(&self, hud: &HudParams<'_>) {
        if let Some(orders) = &hud.orders {
            self.operation(hud, orders);
            return;
        }
        let cx = self.w * 0.5;
        if let Some(sk) = hud.skirmish
            && !sk.zones.is_empty()
        {
            let left = cx - sk.zones.len() as f32 * 89.;
            self.shade(left - 69., 28., (cx - left + 69.) * 2., 52., 0.14, 0.86);
            for (i, z) in sk.zones.iter().enumerate() {
                let x = left + 89. + i as f32 * 178.;
                let col = match z.owner {
                    Some(Faction::ContinentalMilitia) => CYAN,
                    Some(Faction::OrbitalCrown) => RED,
                    None => WHITE,
                };
                if i > 0 {
                    self.bar(x - 89., 36., 1., 36., GREY.gamma_multiply(0.42));
                }
                self.p.rect_stroke(
                    Rect::from_center_size(self.pos(x, 45.), vec2(22., 21.) * self.scale),
                    0.,
                    Stroke::new(1.45 * self.scale, col),
                    egui::StrokeKind::Inside,
                );
                self.text(x, 45., Align2::CENTER_CENTER, z.id.label(), 14., col);
                if hud.solo {
                    // The chevrons describe live enemy assignments. Losses
                    // remove the warning until a second squad is available.
                    let pressure = sk
                        .infantry
                        .iter()
                        .filter(|i| i.alive && i.faction != sk.pilot_faction && i.objective == z.id)
                        .count();
                    if pressure > 5 {
                        let enemy = if sk.pilot_faction == Faction::ContinentalMilitia {
                            RED
                        } else {
                            CYAN
                        };
                        for offset in [24., 31.] {
                            self.line((x + offset, 40.), (x + offset - 5., 45.), 2., enemy);
                            self.line((x + offset, 50.), (x + offset - 5., 45.), 2., enemy);
                        }
                    }
                }
                self.text(x, 67., Align2::CENTER_CENTER, &z.title, 12.6, WHITE);
                let len = z.control.abs() * 80.;
                self.bar(
                    x - len,
                    78.,
                    len * 2.,
                    2.,
                    if z.control > 0. { CYAN } else { RED },
                );
            }
            self.p.add(Shape::convex_polygon(
                vec![
                    self.pos(cx - 123., 81.),
                    self.pos(cx + 123., 81.),
                    self.pos(cx + 111., 104.),
                    self.pos(cx - 111., 104.),
                ],
                INK.gamma_multiply(0.8),
                Stroke::NONE,
            ));
            self.text(
                cx - 94.,
                92.,
                Align2::LEFT_CENTER,
                format!("MILITIA  {:.0}", sk.militia_tickets),
                13.,
                CYAN,
            );
            self.text(cx, 92., Align2::CENTER_CENTER, "–", 12., GREY);
            self.text(
                cx + 94.,
                92.,
                Align2::RIGHT_CENTER,
                format!("{:.0}  CROWN", sk.crown_tickets),
                13.,
                RED,
            );
            return;
        }

        let heading = (-hud.snap.yaw.to_degrees()).rem_euclid(360.);
        let mut tape = egui::Mesh::default();
        for (x, alpha) in [(-208., 0), (-125., 135), (0., 160), (125., 135), (208., 0)] {
            let col = Color::from_rgba_unmultiplied(7, 14, 22, alpha);
            tape.colored_vertex(self.pos(cx + x, 20.), col);
            tape.colored_vertex(self.pos(cx + x, 47.), col);
        }
        for i in (0..8).step_by(2) {
            tape.add_triangle(i, i + 1, i + 2);
            tape.add_triangle(i + 1, i + 3, i + 2);
        }
        self.p.add(tape);
        let tick = (heading / 5.).round() as i32;
        let compass = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
        for i in tick - 12..=tick + 12 {
            let x = cx + (i as f32 * 5. - heading) * 3.1;
            let opacity = (1. - ((x - cx).abs() - 130.).max(0.) / 65.).clamp(0., 1.);
            let col = WHITE.gamma_multiply(opacity);
            if i % 9 == 0 {
                self.text(
                    x,
                    30.,
                    Align2::CENTER_CENTER,
                    compass[i.div_euclid(9).rem_euclid(8) as usize],
                    13.,
                    col,
                );
            }
            self.bar(
                x - 0.65,
                if i % 3 == 0 { 38. } else { 41. },
                1.3,
                if i % 3 == 0 { 7. } else { 4. },
                col,
            );
        }
        self.line(
            (cx - 155., 47.),
            (cx + 155., 47.),
            0.85,
            GREY.gamma_multiply(0.7),
        );
        self.p.add(Shape::convex_polygon(
            vec![
                self.pos(cx - 6., 47.),
                self.pos(cx + 6., 47.),
                self.pos(cx, 53.),
            ],
            GOLD,
            Stroke::NONE,
        ));
    }

    fn squad(&self, hud: &HudParams<'_>) {
        let Some(s) = hud.squad.filter(|_| !hud.story && hud.solo) else {
            return;
        };
        let (x, y) = (self.w - 300., 21.);
        let (state, color) = if !s.ordered {
            ("PATROL", GREY)
        } else if s.alive + s.frames == 0 {
            ("REGROUPING", GOLD)
        } else if s.in_zone + s.frames_in_zone == 0 {
            ("MOVING", CYAN)
        } else if s.hostiles > 0 {
            ("IN CONTACT", RED)
        } else {
            ("ON SITE", CYAN)
        };
        let height = if s.action.is_some() { 111. } else { 83. };
        self.panel(x, y, 278., height, color);
        let left = Align2::LEFT_CENTER;
        self.text(x + 13., y + 15., left, "SQUAD", 14., WHITE);
        self.text(x + 265., y + 15., Align2::RIGHT_CENTER, state, 13., color);
        for (i, id) in orbital_rebellion_engine::CapturePointId::ALL
            .into_iter()
            .enumerate()
        {
            let active = s.ordered && id == s.zone;
            let cell = x + 13. + 86. * i as f32;
            self.bar(
                cell,
                y + 30.,
                80.,
                22.,
                if active {
                    GOLD
                } else {
                    GREY.gamma_multiply(0.18)
                },
            );
            self.text(
                cell + 40.,
                y + 41.,
                Align2::CENTER_CENTER,
                format!("[{}]    {}", 6 + i, id.label()),
                13.,
                if active { INK } else { WHITE },
            );
        }
        let report = if s.ordered {
            format!(
                "AT {}     {} / {} INFANTRY      {} / {} FRAMES",
                s.zone.label(),
                s.in_zone,
                s.alive,
                s.frames_in_zone,
                s.frames
            )
        } else {
            format!(
                "{} INFANTRY      {} FRAMES      /      ORDER 6–8",
                s.alive, s.frames
            )
        };
        self.text(x + 13., y + 67., left, report, 12., GREY);
        if let Some(action) = s.action {
            use orbital_rebellion_engine::{FrameModelKind, SquadAction};
            let name =
                |kind: FrameModelKind| kind.display_name().split_whitespace().next().unwrap_or("");
            let (label, accent) = match action {
                SquadAction::Supporting { cover, flank } => (
                    format!("{} COVERS  /  {} FLANKS", name(cover), name(flank)),
                    CYAN,
                ),
                SquadAction::Withdraw(kind) => (format!("{} PULLING BACK", name(kind)), GOLD),
                SquadAction::Melee(kind) => (format!("{} IN CLOSE COMBAT", name(kind)), GOLD),
                SquadAction::Escort(kind) => (format!("{} LEADS INFANTRY", name(kind)), CYAN),
            };
            self.bar(x + 13., y + 82., 252., 1., accent.gamma_multiply(0.5));
            self.text(x + 13., y + 96., left, label, 12.5, accent);
        }
    }

    fn knox_contact(&self, hud: &HudParams<'_>, x: f32, y: f32) {
        let priority = hud.knox.priority_target;
        let accent = if priority { GOLD } else { CYAN };
        let mode = if priority { "MARKED" } else { "TRACKING" };
        let name = hud.knox.target_name;
        self.panel(x, y, 302., 31., accent);
        if let Some(name) = name {
            self.text(
                x + 12.,
                y + 15.,
                Align2::LEFT_CENTER,
                format!("{mode}   /   {name}"),
                12.,
                accent,
            );
        } else {
            self.text(x + 12., y + 15., Align2::LEFT_CENTER, "SCANNING", 12., GREY);
        }
        self.text(
            x + 290.,
            y + 15.,
            Align2::RIGHT_CENTER,
            "[V]  MARK",
            12.,
            WHITE,
        );
        if let Some(target) = hud.knox.target_pos
            && let Some((px, py)) = self.project(hud, target)
            && py > 150.
            && py < self.h - 126.
            && px > 32.
            && px < self.w - 32.
        {
            for a in [-1., 1.] {
                for b in [-1., 1.] {
                    let corner = (px + 18. * a, py + 18. * b);
                    for to in [(px + 10. * a, corner.1), (corner.0, py + 10. * b)] {
                        self.line(corner, to, 3.6, INK);
                        self.line(corner, to, 1.8, accent);
                    }
                }
            }
        }
    }

    fn knox(&self, hud: &HudParams<'_>) {
        let frame_id = match hud.local_player.map(|p| p.core_state) {
            Some(NetCoreOwnership::AutonomousFrame(id)) => Some(id),
            Some(_) => None,
            None => match hud.knox.state {
                KnoxCoreState::AutonomousFrame { frame_id, .. } => Some(frame_id),
                _ => None,
            },
        };
        let posture = hud
            .local_player
            .map_or(hud.knox.posture, |p| p.posture)
            .label();
        if let Some(id) = frame_id
            && let Some(frame) = hud.frames.iter().find(|f| f.id == id)
            && let Some((x, y)) = self.project(hud, frame.position + Vec3::Y * 7.45)
            && y > 103.
            && y < self.h - 100.
            && x > 75.
            && x < self.w - 75.
        {
            self.bar(x - 69., y - 10., 138., 21., INK.gamma_multiply(0.77));
            self.text(
                x,
                y,
                Align2::CENTER_CENTER,
                format!(
                    "KNOX   {}   {:.0}%",
                    posture,
                    (1. - frame.hull_damage_ratio) * 100.
                ),
                11.,
                CYAN,
            );
        }
        let mode = if frame_id.is_some() {
            if hud.knox.embark_ready {
                "READY TO EMBARK"
            } else {
                posture
            }
        } else if hud.active_frame.is_some() {
            "CO-PILOT LINK"
        } else {
            "LANTERN CORE"
        };
        let left = if hud.story { self.w - 324. } else { 22. };
        let top = 21.;
        let center = self.pos(left + 35., top + 34.);
        let subtitle = hud.active_bark.map(|b| {
            self.p.layout(
                b.subtitle.clone(),
                FontId::proportional(13.0 * self.scale),
                WHITE,
                219. * self.scale,
            )
        });
        let height = subtitle
            .as_ref()
            .map_or(68., |s| (s.size().y / self.scale + 41.).max(68.));
        self.panel(left, top, 302., height, CYAN);
        if frame_id.is_some()
            && hud.solo
            && hud.skirmish.is_some()
            && hud.knox.posture != orbital_rebellion_engine::KnoxPosture::Embark
        {
            self.knox_contact(hud, left, top + height + 4.);
        }
        self.bar(
            left + 68.,
            top + 2.,
            1.,
            height - 4.,
            CYAN.gamma_multiply(0.28),
        );
        // Machined brass ring, dark insulator, cyan lens and four mounting bolts.
        let pulse = if subtitle.is_some() {
            1.15 + (hud.time_sec * 20.).sin() * 0.15
        } else {
            0.9
        };
        for (r, col) in [
            (27., Color::from_rgb(48, 67, 69)),
            (24., Color::from_rgb(123, 79, 36)),
            (22., GOLD),
            (20., Color::from_rgb(109, 70, 34)),
            (18., INK),
            (16., Color::from_rgb(25, 98, 110)),
            (13., Color::from_rgb(38, 146, 156)),
            (10., CYAN),
            (6., WHITE),
        ] {
            self.p.circle_filled(
                center,
                self.scale * r * if r <= 13. { pulse } else { 1. },
                col,
            );
        }
        for d in [vec2(-1., 0.), vec2(0., -1.), vec2(1., 0.), vec2(0., 1.)] {
            let c = center + d * (22. * self.scale);
            self.p.circle_filled(c, 3. * self.scale, GOLD);
            self.p.circle_filled(c, 1.5 * self.scale, INK);
        }
        self.text(
            left + 81.,
            top + 17.,
            Align2::LEFT_CENTER,
            "KNOX",
            15.,
            WHITE,
        );
        self.text(left + 139., top + 17., Align2::LEFT_CENTER, mode, 12., CYAN);
        self.bar(left + 81., top + 30., 204., 1., GREY.gamma_multiply(0.32));
        if let Some(sub) = subtitle {
            self.p.galley(self.pos(left + 81., top + 35.), sub, WHITE);
        } else {
            self.text(
                left + 81.,
                top + 48.,
                Align2::LEFT_CENTER,
                "[Q]   Cycle orders       [1–5]   Select",
                12.4,
                GREY,
            );
        }
    }

    fn ammo(&self, hud: &HudParams<'_>) {
        let (x, y) = (self.w - 262., self.h - 101.);
        let w = hud.snap.weapon;
        let pad = Align2::LEFT_CENTER;
        if let Some(c) = hud.active_combat {
            let right = self.w - 35.;
            let label = if hud.snap.camera_mode == CameraMode::ThirdPersonChase {
                "3RD PERSON"
            } else {
                "COCKPIT"
            };
            let align = Align2::RIGHT_CENTER;
            self.shade(right - 255., y - 49., 290., 134., 0.26, 0.96);
            self.text(
                right,
                y - 32.,
                align,
                format!("[V]   CAMERA   {label}"),
                12.5,
                WHITE,
            );
            self.text(right, y - 10., align, "[X]   EJECT TO FOOT", 12.5, WHITE);
            self.bar(right - 168., y + 7., 168., 1., WHITE.gamma_multiply(0.53));
            let name = c
                .primary_weapon
                .map(|kind| hud.frame_tuning.weapon_spec(kind).display_name)
                .unwrap_or_else(|| "PRIMARY OFFLINE".to_string());
            let (status, col) = if c.primary_weapon.is_none() {
                ("GRAFT RIGHT ARM", RED)
            } else if w.fire_cooldown > 0. {
                ("CYCLING", GOLD)
            } else {
                ("READY", WHITE)
            };
            self.text(right, y + 32., align, status, 21., col);
            self.text(right, y + 58., align, name, 12.5, WHITE);
            return;
        }
        self.panel(x, y, 240., 79., GOLD);
        self.text(
            x + 14.,
            y + 16.,
            pad,
            &hud.weapon_spec.display_name,
            13.,
            WHITE,
        );
        self.bar(x + 14., y + 29., 211., 1., GOLD.gamma_multiply(0.5));
        self.text(
            x + 12.,
            y + 52.,
            pad,
            format!("{:02}", w.ammo_in_mag),
            34.,
            if w.ammo_in_mag == 0 { RED } else { WHITE },
        );
        self.text(
            x + 62.,
            y + 55.,
            pad,
            format!("/ {:03}", w.reserve_ammo),
            16.,
            GREY,
        );

        let reload = w.reload_remaining > 0.;
        let label = if reload {
            "RELOADING"
        } else if w.ammo_in_mag == 0 && w.reserve_ammo > 0 {
            "[R]  RELOAD"
        } else if hud.weapon_spec.automatic {
            "AUTO"
        } else {
            "SEMI"
        };
        let ratio = if reload {
            1. - w.reload_remaining / hud.weapon_spec.reload_duration.max(0.01)
        } else {
            w.ammo_in_mag as f32 / hud.weapon_spec.magazine_size.max(1) as f32
        };
        self.text(x + 226., y + 46., Align2::RIGHT_CENTER, label, 11., GOLD);
        for i in 0..12 {
            let col = if (i as f32) < ratio * 12. {
                GOLD
            } else {
                GREY.gamma_multiply(0.3)
            };
            self.bar(x + 132. + i as f32 * 8., y + 58., 6., 6., col);
        }
    }

    fn pilot(&self, hud: &HudParams<'_>) {
        let p = hud.snap;
        let speed = p.velocity.with_y(0.).length();
        let stance = match p.traversal {
            TraversalState::Grounded if p.sprinting => "SPRINT",
            TraversalState::Grounded => "GROUND",
            TraversalState::Sliding => "SLIDE",
            TraversalState::WallRunning { .. } => "WALL-RUN",
            TraversalState::Mantling => "MANTLE",
            TraversalState::Grappling { .. } => "GRAPPLE",
            TraversalState::Airborne => "AIR",
        };
        let x = 22.;
        let y = self.h - 101.;
        self.panel(x, y, 276., 79., CYAN);
        self.text(x + 14., y + 16., Align2::LEFT_CENTER, "PILOT", 14., WHITE);
        if let Some(sk) = hud.skirmish {
            let health = hud.local_player.map_or(sk.pilot_health, |p| p.health);
            let col = if health < 0.3 * PILOT_MAX_HEALTH {
                RED
            } else {
                CYAN
            };
            self.bar(x + 78., y + 13., 140., 7., GREY.gamma_multiply(0.3));
            self.bar(
                x + 78.,
                y + 13.,
                140. * (health / PILOT_MAX_HEALTH).clamp(0., 1.),
                7.,
                col,
            );
            self.text(
                x + 261.,
                y + 16.,
                Align2::RIGHT_CENTER,
                format!("{health:.0}"),
                14.,
                col,
            );
        } else {
            let sector = match hud.sector {
                ActiveSector::Courtyard => "COLONIAL COURTYARD",
                ActiveSector::BarnHangar => "BARN HANGAR",
                ActiveSector::CoastalStarFort => "COASTAL STAR-FORT",
                ActiveSector::ConcordValley => "CONCORD VALLEY",
            };
            self.text(x + 261., y + 16., Align2::RIGHT_CENTER, sector, 12., GREY);
        }
        self.bar(x + 14., y + 29., 248., 1., CYAN.gamma_multiply(0.44));
        for (i, (label, ready)) in [
            ("DOUBLE JUMP", p.double_jump_available),
            ("SLIDE", p.slide_ready),
        ]
        .iter()
        .enumerate()
        {
            let x = x + 14. + i as f32 * 113.;
            let col = if *ready {
                CYAN
            } else {
                GREY.gamma_multiply(0.65)
            };
            self.bar(x, y + 40., 6., 6., col);
            self.text(x + 12., y + 43., Align2::LEFT_CENTER, label, 11., col);
        }
        self.text(
            x + 14.,
            y + 63.,
            Align2::LEFT_CENTER,
            format!("{stance}    {speed:.1} m/s"),
            11.5,
            WHITE,
        );
        self.text(
            x + 261.,
            y + 63.,
            Align2::RIGHT_CENTER,
            "[F1]   CONTROLS",
            11.5,
            GREY,
        );
    }

    fn instrument_panel(&self, hud: &HudParams<'_>, f: &FrameSnapshot, c: &FrameCombatSnapshot) {
        let (x, y) = (22., self.h - 157.);
        self.panel(x, y, 308., 135., CYAN);
        let label = if hud.snap.camera_mode == CameraMode::FirstPersonCockpit {
            "[V]   COCKPIT"
        } else {
            "[V]   CHASE"
        };
        self.text(
            x + 12.,
            y + 16.,
            Align2::LEFT_CENTER,
            f.kind.display_name(),
            13.,
            WHITE,
        );
        self.text(x + 295., y + 16., Align2::RIGHT_CENTER, label, 11., GREY);
        let integrity = if f.critical_eject_warning { RED } else { CYAN };
        self.bar(x + 12., y + 29., 284., 6., GREY.gamma_multiply(0.31));
        self.bar(
            x + 12.,
            y + 29.,
            284. * (1. - f.hull_damage_ratio).clamp(0., 1.),
            6.,
            integrity,
        );
        // Each plate follows its own socket, including grafts from another Chassis.
        let cx = x + 46.;
        let cy = y + 45.;
        let plate = |x: f32, y: f32, w: f32, h: f32, socket| {
            let state = c.limb(socket);
            let col = if state.severed {
                RED
            } else if state.ratio() < 0.6 {
                GOLD
            } else {
                CYAN
            };
            let rect =
                Rect::from_min_size(self.pos(cx + x - w * 0.5, cy + y), vec2(w, h) * self.scale);
            if !state.severed {
                self.p.rect_filled(rect, 2.0, col.gamma_multiply(0.36));
            }
            self.p.rect_stroke(
                rect,
                2.0,
                Stroke::new(1.1 * self.scale, col),
                egui::StrokeKind::Inside,
            );
        };
        plate(0., 0., 12., 9., LimbSocket::Head);
        plate(0., 11., 23., 22., LimbSocket::Core);
        plate(0., 35., 18., 8., LimbSocket::Core);
        for sign in [-1., 1.] {
            let left = sign < 0.;
            let shoulder = if left {
                LimbSocket::LeftPauldron
            } else {
                LimbSocket::RightPauldron
            };
            let arm = if left {
                LimbSocket::LeftArm
            } else {
                LimbSocket::RightArm
            };
            plate(sign * 21., 9., 15., 12., shoulder);
            plate(sign * 21., 22., 9., 12., arm);
            plate(sign * 23., 35., 11., 13., arm);
            plate(sign * 8., 44., 11., 15., LimbSocket::Core);
            plate(sign * 10., 60., 12., 14., LimbSocket::Core);
            plate(sign * 11., 75., 14., 6., LimbSocket::Core);
        }
        let text = Align2::LEFT_CENTER;
        self.text(
            x + 90.,
            y + 50.,
            text,
            format!("CORE   {:.0} / {:.0}", f.hull, f.max_hull),
            13.,
            integrity,
        );
        let shield = if c.shield_raised {
            "SHIELD UP"
        } else if c.has_offhand_shield {
            "SHIELD"
        } else {
            "NO SHIELD"
        };
        self.text(
            x + 221.,
            y + 50.,
            text,
            shield,
            11.,
            if c.has_offhand_shield { CYAN } else { RED },
        );
        for (i, (sock, name)) in [
            (LimbSocket::Head, "HEAD"),
            (LimbSocket::LeftPauldron, "L PAD"),
            (LimbSocket::RightPauldron, "R PAD"),
            (LimbSocket::LeftArm, "L ARM"),
            (LimbSocket::RightArm, "R ARM"),
        ]
        .into_iter()
        .enumerate()
        {
            let l = c.limb(sock);
            let (status, col) = if l.severed {
                ("LOST".to_owned(), RED)
            } else {
                (
                    format!("{:.0}%  {}", l.ratio() * 100., l.origin_kind.short_tag()),
                    if l.ratio() < 0.6 { GOLD } else { GREY },
                )
            };
            let dx = x + 90. + if i > 0 && i % 2 == 0 { 106. } else { 0. };
            self.text(
                dx,
                y + 67. + i.div_ceil(2) as f32 * 14.,
                text,
                format!("{name}  {status}"),
                10.7,
                col,
            );
        }
        self.text(
            x + 90.,
            y + 117.,
            text,
            if f.boosting() { "BOOST" } else { "DASH" },
            11.,
            if f.boosting() || f.dash_ready() {
                CYAN
            } else {
                GREY.gamma_multiply(0.5)
            },
        );
        self.text(
            x + 134.,
            y + 117.,
            text,
            if f.flying() { "FLY" } else { "HOP" },
            11.,
            if f.flying() || f.hop_cooldown <= 0. {
                CYAN
            } else {
                GREY.gamma_multiply(0.5)
            },
        );
        self.text(
            x + 176.,
            y + 117.,
            text,
            format!("{:.1} m/s", f.velocity.with_y(0.).length()),
            11.,
            WHITE,
        );
        self.text(x + 294., y + 117., Align2::RIGHT_CENTER, "[F1]", 11., GREY);
    }
    fn damage_display(&self, f: &FrameSnapshot, combat: &FrameCombatSnapshot) {
        let (x, y) = (88., self.h - 188.);
        self.shade(0., y - 16., 257., 204., 0.04, 0.65);
        let plate = |socket: LimbSocket, sign: f32, outline: &[(f32, f32)]| {
            let state = combat.limb(socket);
            let col = if state.severed || state.ratio() < 0.31 {
                RED
            } else if state.ratio() < 0.7 {
                GOLD
            } else {
                Color::from_rgb(209, 233, 237)
            };
            let path: Vec<_> = outline
                .iter()
                .map(|(u, v)| self.pos(x + sign * u, y + v))
                .collect();
            if state.severed {
                self.p.extend(Shape::dashed_line(
                    &[path.as_slice(), &[path[0]]].concat(),
                    Stroke::new(self.scale, col),
                    self.scale * 4.,
                    self.scale * 3.,
                ));
            } else {
                let alpha = if state.ratio() < 0.7 { 0.46 } else { 0.14 };
                self.p.add(Shape::closed_line(
                    path.clone(),
                    Stroke::new(2.7 * self.scale, INK.gamma_multiply(0.64)),
                ));
                self.p.add(Shape::convex_polygon(
                    path,
                    col.gamma_multiply(alpha),
                    Stroke::new(self.scale, col),
                ));
            }
        };
        let core = LimbSocket::Core;
        plate(
            LimbSocket::Head,
            1.,
            &[
                (-8., 15.),
                (-7., 6.),
                (-3., 2.),
                (4., 2.),
                (8., 7.),
                (7., 16.),
                (0., 19.),
            ],
        );
        plate(
            LimbSocket::Head,
            1.,
            &[(-6., 9.), (6., 9.), (4., 12.), (-4., 12.)],
        );
        plate(
            core,
            1.,
            &[
                (-19., 20.),
                (19., 20.),
                (16., 41.),
                (11., 48.),
                (-11., 48.),
                (-16., 41.),
            ],
        );
        plate(
            core,
            1.,
            &[(-13., 50.), (13., 50.), (14., 60.), (-14., 60.)],
        );
        for sign in [-1., 1.] {
            let shoulder = if sign < 0. {
                LimbSocket::LeftPauldron
            } else {
                LimbSocket::RightPauldron
            };
            let arm = if sign < 0. {
                LimbSocket::LeftArm
            } else {
                LimbSocket::RightArm
            };
            plate(
                shoulder,
                sign,
                &[
                    (21., 21.),
                    (37., 15.),
                    (43., 19.),
                    (45., 30.),
                    (26., 36.),
                    (21., 31.),
                ],
            );
            plate(arm, sign, &[(28., 38.), (40., 34.), (41., 51.), (31., 53.)]);
            plate(
                arm,
                sign,
                &[(31., 55.), (43., 53.), (47., 75.), (37., 77.), (31., 68.)],
            );
            plate(
                arm,
                sign,
                &[(37., 79.), (46., 77.), (47., 85.), (43., 89.), (37., 86.)],
            );
            plate(
                core,
                sign,
                &[(2., 62.), (20., 62.), (23., 76.), (8., 82.), (2., 74.)],
            );
            plate(
                core,
                sign,
                &[(10., 84.), (24., 79.), (28., 103.), (15., 105.)],
            );
            plate(
                core,
                sign,
                &[
                    (15., 107.),
                    (29., 105.),
                    (35., 123.),
                    (34., 144.),
                    (22., 143.),
                    (15., 121.),
                ],
            );
            plate(
                core,
                sign,
                &[(18., 109.), (27., 107.), (30., 119.), (21., 121.)],
            );
            plate(
                core,
                sign,
                &[(21., 145.), (34., 146.), (43., 159.), (22., 159.)],
            );
        }
        self.p.circle_stroke(
            self.pos(x, y + 33.),
            7. * self.scale,
            Stroke::new(1.1 * self.scale, GOLD),
        );
        let col = if f.critical_eject_warning { RED } else { WHITE };
        let left = Align2::LEFT_CENTER;
        self.text(x + 58., y + 61., left, "ARMOR", 12., GREY);
        self.text(
            x + 58.,
            y + 84.,
            left,
            format!("{:.0}%", (1. - f.hull_damage_ratio) * 100.),
            25.,
            col,
        );
        self.text(
            x + 58.,
            y + 110.,
            left,
            if f.boosting() { "BOOST" } else { "DASH" },
            10.7,
            if f.boosting() || f.dash_ready() {
                WHITE
            } else {
                GREY.gamma_multiply(0.5)
            },
        );
        self.text(
            x + 99.,
            y + 110.,
            left,
            if f.flying() { "FLY" } else { "HOP" },
            10.7,
            if f.flying() || f.hop_cooldown <= 0. {
                WHITE
            } else {
                GREY.gamma_multiply(0.5)
            },
        );
        let shield = if combat.shield_raised {
            "SHIELD UP"
        } else if combat.has_offhand_shield {
            "SHIELD"
        } else {
            "SHIELD LOST"
        };
        self.text(
            x + 58.,
            y + 126.,
            left,
            shield,
            10.7,
            if combat.has_offhand_shield { CYAN } else { RED },
        );
    }

    fn frame(&self, hud: &HudParams<'_>, f: &FrameSnapshot, c: &FrameCombatSnapshot) {
        if hud.show_help || hud.snap.camera_mode == CameraMode::FirstPersonCockpit {
            self.instrument_panel(hud, f, c);
        } else {
            self.damage_display(f, c);
        }
        if hud.solo && !hud.show_help {
            let x = self.w * 0.5;
            let mut y = self.h - 135.;
            if f.kind == orbital_rebellion_engine::FrameModelKind::Spectre {
                let status = if f.flying() {
                    let mode = if f.velocity.y > 0.5 {
                        "CLIMB"
                    } else if f.velocity.y < -0.5 {
                        "DESCENT"
                    } else {
                        "HOVER"
                    };
                    format!(
                        "{mode}    ALT {:.0} M    [SPACE] UP    [CTRL] DOWN",
                        f.position.y
                    )
                } else {
                    "HOLD [SPACE] FOR FLIGHT".to_string()
                };
                self.shade(x - 156., y - 13., 312., 26., 0.12, 0.82);
                self.text(x, y, Align2::CENTER_CENTER, status, 12., CYAN);
                y -= 28.;
            }
            if !f.grounded {
                let (label, color) = if f.air_dashing() {
                    ("AIR DASH    /    ACTIVE".to_owned(), GOLD)
                } else if f.dash_ready() {
                    ("[SHIFT]    AIR DASH READY".to_owned(), CYAN)
                } else if f.flying() {
                    (format!("AIR DASH    /    {:.1} S", f.dash_cooldown), WHITE)
                } else {
                    ("AIR DASH    /    LAND TO RESET".to_owned(), GREY)
                };
                self.shade(x - 111., y - 12., 222., 24., 0.18, 0.84);
                self.text(x, y, Align2::CENTER_CENTER, label, 12., color);
            }
        }
        let mut line = if hud.skirmish.is_some() { 142. } else { 82. };
        if f.critical_eject_warning {
            self.message(line, "REACTOR CRITICAL     [X]  EJECT", RED);
            line += 42.;
        }
        if c.optics_comms_degraded {
            self.message(line, "HEAD LOST     OPTICS / COMMS DEGRADED", GOLD);
        }
    }

    fn dial(&self, x: f32, y: f32, label: &str, ratio: f32, col: Color) {
        let center = self.pos(x, y);
        for (r, c) in [
            (32., INK),
            (30., Color::from_rgb(113, 98, 73)),
            (28., Color::from_rgb(61, 66, 64)),
            (26., INK),
        ] {
            self.p.circle_filled(center, r * self.scale, c);
        }
        let on_dial = |t: f32, r: f32| {
            let (s, c) = (-3.95 + t * 4.76).sin_cos();
            (x + r * c, y + r * s)
        };
        for i in 0..=16 {
            let t = i as f32 / 16.;
            self.line(
                on_dial(t, if i % 4 == 0 { 17. } else { 20. }),
                on_dial(t, 23.),
                1.,
                GREY,
            );
        }
        let pos = ratio.clamp(0., 1.);
        self.line(on_dial(pos, -4.), on_dial(pos, 20.), 1.4, col);
        self.p.circle_filled(center, 3. * self.scale, GOLD);
        self.text(x, y + 12., Align2::CENTER_CENTER, label, 8.3, WHITE);
    }

    fn cockpit(&self, f: &FrameSnapshot) {
        let housing = Color::from_rgb(48, 53, 54);
        let metal = Color::from_rgb(113, 118, 119);
        let brass = Color::from_rgb(147, 111, 65);
        let warn = if f.critical_eject_warning { RED } else { GOLD };
        let cx = self.w * 0.5;
        let cy = self.h - 44.;
        for sign in [-1., 1.] {
            let x = cx + sign * self.w * 0.09;
            for i in 0..13 {
                let y = self.h * 0.5 + (i - 6) as f32 * 8.;
                let end = (x + sign * if i % 3 == 0 { 11. } else { 5. }, y);
                self.line((x, y), end, 2.3, INK.gamma_multiply(0.6));
                self.line((x, y), end, 1., WHITE);
            }
            // Flush bolts and retaining plates embedded in the overhead.
            for i in 0..4 {
                let pt = self.pos(cx + sign * (207. + i as f32 * 24.), self.h * 0.103);
                self.p.circle_filled(pt, self.scale * 4.8, INK);
                self.p.circle_filled(pt, self.scale * 3.3, metal);
                self.p.circle_filled(pt, self.scale * 1.8, INK);
            }
        }

        // Caged brass ejection handle. The striped grip sits above two levers
        // mounted in the sloping console, clear of the center firing lane.
        let handle = cx - 208.;
        for sign in [-1., 1.] {
            let x = handle + sign * 62.;
            let foot = (x + sign * 9., self.h);
            for (w, col) in [(15., INK), (11., brass), (3., GOLD)] {
                self.line((x, cy - 30.), foot, w, col);
            }
            self.bar(x - 16., cy + 12., 32., 36., INK);
            self.bar(x - 12., cy + 16., 24., 28., housing);
            self.p
                .circle_filled(self.pos(x, cy + 30.), 6. * self.scale, metal);
            self.p
                .circle_filled(self.pos(x, cy + 30.), 3. * self.scale, INK);
        }
        self.bar(handle - 70., cy - 47., 140., 36., INK);
        self.bar(handle - 66., cy - 44., 132., 30., warn);
        for j in 0..8 {
            let x = handle - 62. + j as f32 * 16.;
            for y in [cy - 43., cy - 20.] {
                self.line((x, y + 5.), (x + 5., y), 4.5, INK);
            }
        }
        self.text(
            handle,
            cy - 29.,
            Align2::CENTER_CENTER,
            "[X]  LIBERTY OR EJECT",
            10.8,
            INK,
        );
        self.dial(cx - 56., cy, "ARMOR", 1. - f.hull_damage_ratio, warn);
        self.dial(cx + 22., cy, "M/S", f.velocity.length() / 20., CYAN);
        for i in 0..7 {
            let x = cx + 90. + i as f32 * 23.;
            let y = cy - 20.;
            self.bar(x, y, 19., 48., INK);
            self.bar(x + 2., y + 2., 15., 44., housing);
            let lamp = if f.critical_eject_warning {
                RED
            } else if i < 3 {
                GOLD
            } else {
                CYAN
            };
            self.p.circle_filled(
                self.pos(x + 9.5, y + 10.),
                10. * self.scale,
                lamp.gamma_multiply(0.2),
            );
            self.bar(x + 4., y + 7., 11., 5., lamp);
            self.bar(x + 5., y + 19., 9., 22., INK);
            let toggle = y + 21. + (i % 2) as f32 * 10.;
            self.bar(x + 4., toggle, 11., 8., metal);
            self.bar(x + 4., toggle, 11., 2., GREY);
        }
    }

    fn message(&self, y: f32, label: &str, col: Color) {
        let galley = self.p.layout(
            label.to_string(),
            FontId::new(14. * self.scale, egui::FontFamily::Name("Display".into())),
            WHITE,
            self.w * 0.42 * self.scale,
        );
        let w = galley.size().x / self.scale;
        let h = galley.size().y / self.scale;
        let x = (self.w - w) * 0.5;
        self.panel(x - 14., y - 9. - h * 0.5, w + 28., h + 18., col);
        self.bar(x - 14., y - h * 0.5 - 7., 3., h + 9., col);
        self.p.galley(self.pos(x, y - h * 0.5), galley, WHITE);
    }

    fn interaction(&self, hud: &HudParams<'_>) {
        let y = self.h * 0.71;
        if let Some(p) = hud.nearby_pickup {
            self.message(
                y,
                &format!(
                    "[E]  SWAP FOR {}    {:02} / {:03}",
                    p.display_name, p.ammo_in_mag, p.reserve_ammo
                ),
                GOLD,
            );
        } else if let Some(graft) = hud.active_combat.and_then(|c| c.active_graft) {
            self.message(
                y,
                &format!("FIELD GRAFTING    {} ARM", graft.origin_kind.display_name()),
                CYAN,
            );
            self.bar(self.w * 0.5 - 110., y + 21., 220., 6., INK);
            self.bar(
                self.w * 0.5 - 110.,
                y + 21.,
                220. * graft.progress(),
                6.,
                CYAN,
            );
        } else if let Some(debris) = hud.nearby_debris
            && let Some(c) = hud.active_combat
            && let Some(side) = debris.salvageable_arm
        {
            let label = if c.limb(side.socket()).is_intact_full() {
                let name = if side == ArmSide::Left {
                    "LEFT"
                } else {
                    "RIGHT"
                };
                format!("FIELD GRAFT BLOCKED    {name} ARM INTACT")
            } else {
                format!(
                    "HOLD [H]   FIELD GRAFT {} ARM    {:.0} ARMOR",
                    debris.origin_kind.display_name(),
                    debris.remaining_armor
                )
            };
            self.message(y, &label, CYAN);
        } else if let Some(wpn) = hud.nearby_frame_weapon
            && hud
                .active_combat
                .is_some_and(|c| !c.limb(LimbSocket::RightArm).severed)
        {
            self.message(
                y,
                &format!(
                    "[E]  PICK UP {}",
                    hud.frame_tuning.weapon_spec(wpn.kind).display_name
                ),
                GOLD,
            );
        } else if let Some(f) = hud.nearby_frame {
            let name = f.kind.display_name();
            let armor = (1. - f.hull_damage_ratio) * 100.;
            let prompt = match (f.power, hud.snap.has_lantern_core) {
                (ChassisPowerState::Inert, true) => {
                    format!("[E]  SLOT LANTERN CORE & EMBARK   {name}   {armor:.0}%")
                }
                (ChassisPowerState::Inert, false) => {
                    format!("{name} INERT    LANTERN CORE REQUIRED")
                }
                (ChassisPowerState::Powered { .. }, false) => {
                    format!("[E]  EMBARK {name}   {armor:.0}%     [G]  EXTRACT LANTERN CORE")
                }
                (ChassisPowerState::Powered { .. }, true) => {
                    format!("[E]  EMBARK {name}    {armor:.0}%")
                }
            };
            self.message(y, &prompt, CYAN);
        }
    }

    fn controls(&self, hud: &HudParams<'_>) {
        let frame = hud.active_frame.is_some();
        let height = if frame && hud.solo { 284. } else { 242. };
        let (x, y) = (self.w * 0.5 - 246., (self.h - height) * 0.5);
        self.panel(x, y, 492., height, GOLD);
        self.text(
            x + 24.,
            y + 26.,
            Align2::LEFT_CENTER,
            if frame { "TACTICAL FRAME" } else { "PILOT" },
            18.,
            GOLD,
        );
        let mut lines = if frame {
            vec![
                "WASD   Move     Hold SHIFT   Boost     SPACE   Hop     V   Camera",
                "LMB   Fire     RMB / CTRL   Shield     E   Pick up weapon",
                "H   Field Grafting     J   Jettison arm     X   Eject",
            ]
        } else {
            vec![
                "WASD   Move     SHIFT   Sprint     SPACE   Jump     CTRL / C   Slide",
                if hud.orders.is_some() {
                    "LMB   Fire     R   Reload     F / RMB   Grapple"
                } else {
                    "LMB   Fire     R   Reload     F / RMB   Grapple     BACKSPACE   Respawn"
                },
                "E   Swap weapon / Embark     G   Extract Lantern Core",
            ]
        };
        lines.push(
            "Q   Cycle     1   Follow     2   Guard     3   Suppress     4   Hold     5   Embark",
        );
        lines.push(if hud.squad.is_some() {
            "TAB   Tactical map     6 / 7 / 8   Squad to A / B / C     ESC   Pause"
        } else {
            "TAB   Tactical map     F5   Reload assets     ESC   Pause"
        });
        if !frame && hud.solo && hud.skirmish.is_some() {
            lines.push("V   Mark a visible enemy for Knox after ejection");
        }
        if frame && hud.solo {
            lines.push("In air   Tap SHIFT to dash along your aim or steer with WASD");
            lines.push("Add SPACE for up or CTRL / C for down, including diagonals");
            if hud
                .active_frame
                .is_some_and(|f| f.kind == orbital_rebellion_engine::FrameModelKind::Spectre)
            {
                lines.push("Hold SPACE   Climb     Release   Hover     CTRL / C   Descend");
            }
            lines.push("F / MMB   Strike or charge     SHIFT + F   Lunge     RMB + F   Bash");
            lines.push("SPACE then F   Plunge     Tap F in recovery to chain attacks");
        } else if frame && cfg!(debug_assertions) {
            lines.push("K / L / O   Damage tests");
        }
        for (i, line) in lines.iter().enumerate() {
            self.text(
                x + 24.,
                y + 57. + i as f32 * 21.,
                Align2::LEFT_CENTER,
                line,
                12.5,
                WHITE,
            );
        }
        let pos = hud.snap.position;
        self.text(
            x + 24.,
            y + height - 23.,
            Align2::LEFT_CENTER,
            format!(
                "{:.0} FPS       POSITION   {:+.1}   {:+.1}   {:+.1}",
                hud.fps, pos.x, pos.y, pos.z
            ),
            12.,
            CYAN,
        );
    }
}

pub(super) fn draw_pilot_hud(ui: &mut egui::Ui, params: &HudParams<'_>) {
    let screen = ui.ctx().content_rect();
    if !screen.is_positive() {
        return;
    }
    let scale = (screen.width() / 1260.)
        .min(screen.height() / 690.)
        .min(1.65);
    let hud = Hud {
        p: ui.painter(),
        screen,
        scale,
        w: screen.width() / scale,
        h: screen.height() / scale,
    };
    if let Some(f) = params.active_frame
        && params.snap.camera_mode == CameraMode::FirstPersonCockpit
    {
        hud.cockpit(f);
    }
    if params.squad_camera {
        hud.navigation(params);
        hud.squad(params);
        return;
    }
    hud.reticle(params);
    hud.navigation(params);
    hud.squad(params);
    if !params.show_help {
        hud.melee(params);
    }
    if params.active_frame.is_none() || params.active_bark.is_some() || params.show_help {
        hud.knox(params);
    }
    hud.ammo(params);
    if let (Some(frame), Some(combat)) = (params.active_frame, params.active_combat) {
        hud.frame(params, frame, combat);
    } else {
        hud.pilot(params);
    }
    hud.interaction(params);
    if !params.cursor_captured && params.active_frame.is_none() {
        let y = hud.h - 23.;
        hud.shade(hud.w * 0.5 - 118., y - 13., 236., 26., 0.18, 0.82);
        hud.text(
            hud.w * 0.5,
            y,
            Align2::CENTER_CENTER,
            "Click to capture mouse",
            12.,
            WHITE,
        );
    }
    if params.show_help {
        hud.controls(params);
    }
}
