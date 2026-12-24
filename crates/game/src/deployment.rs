//! Solo practice deployment in the live Barn Hangar. Changes stay local to
//! this deck and never overwrite the Pilot's saved refit or campaign.
use crate::{menu_ui::display_font, renderer::CameraView};
use egui::{
    Align2, Color32, Context, CursorIcon, FontId, Id, Key, Pos2, Rect, Sense, Stroke, Ui, Vec2,
    vec2,
};
use glam::vec3;
use orbital_rebellion_engine::{DeploymentSector, Faction, FrameModelKind, FrameVariantCatalog};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Back,
    Deploy,
}

pub struct Deck {
    pub kind: FrameModelKind,
    pub sector: DeploymentSector,
    pub yard: bool,
    pub aboard: bool,
    turn: f32,
    glide: f32,
    zoom: f32,
    zoom_target: f32,
    elevation: f32,
}

impl Default for Deck {
    fn default() -> Self {
        Self {
            kind: FrameModelKind::IronwallSapper,
            sector: DeploymentSector::Courtyard,
            yard: true,
            aboard: true,
            turn: 0.,
            glide: 0.,
            zoom: 0.,
            zoom_target: 0.,
            elevation: 0.,
        }
    }
}

const GOLD: Color32 = Color32::from_rgb(246, 202, 119);
const ICE: Color32 = Color32::from_rgb(142, 215, 248);
const IVORY: Color32 = Color32::from_rgb(248, 244, 230);
const INK: Color32 = Color32::from_rgb(12, 20, 28);
const LIGHT: Color32 = Color32::from_rgb(184, 201, 211);

fn accent(faction: Faction) -> Color32 {
    match faction {
        Faction::ContinentalMilitia => GOLD,
        Faction::OrbitalCrown => ICE,
    }
}

impl Deck {
    pub fn turn(&self) -> f32 {
        self.turn
    }

    pub fn rotate_to(&mut self, angle: f32) {
        self.turn = angle;
        self.glide = 0.;
    }

    /// Rotate the displayed Chassis on the turntable instead of flying
    /// the viewer through the gallery posts. Zoom moves up to the visor.
    pub fn camera(&self, time_sec: f32) -> CameraView {
        let radius = 6.96 - self.zoom * 3.76;
        let angle = -0.23 + (time_sec * 0.32).sin() * 0.18;
        let aim = 3.53 + self.zoom * 1.85 + self.elevation;
        let eye_y = (aim - 0.94 + 0.56 * self.zoom).clamp(1.3, 6.1);
        CameraView {
            eye: vec3(angle.sin() * radius, eye_y, angle.cos() * radius),
            yaw: angle,
            pitch: (aim - eye_y).atan2(radius),
            roll: 0.,
        }
    }

    fn cycle(&mut self, by: isize) {
        let roster = FrameModelKind::ROSTER_ALL;
        let i = roster.iter().position(|k| *k == self.kind).unwrap_or(0);
        self.kind = roster[(i as isize + by).rem_euclid(roster.len() as isize) as usize];
    }

    fn select_destination(&mut self, destination: Option<DeploymentSector>) {
        self.sector = destination.unwrap_or_default();
        self.yard = destination.is_none();
    }

    pub fn draw(&mut self, ctx: &Context, variants: &FrameVariantCatalog) -> Action {
        let screen = ctx.content_rect();
        // Resolve deck shortcuts before egui applies them to any focused
        // button. Enter must always launch the selection shown on screen.
        let (horizontal, vertical, board, launch) = ctx.input_mut(|input| {
            let fresh = |k| {
                input.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Key {
                            key, pressed: true, repeat: false, ..
                        } if *key == k
                    )
                })
            };
            let (board, launch) = (fresh(Key::Space), fresh(Key::Enter));
            let mut key = |k| input.consume_key(egui::Modifiers::NONE, k);
            (
                key(Key::ArrowRight) as isize - key(Key::ArrowLeft) as isize,
                key(Key::ArrowDown) as isize - key(Key::ArrowUp) as isize,
                key(Key::Space) && board,
                key(Key::Enter) && launch,
            )
        });
        if horizontal != 0 {
            self.cycle(horizontal);
        }
        if vertical != 0 {
            let sectors = DeploymentSector::ALL;
            let current = if self.yard {
                0
            } else {
                1 + sectors.iter().position(|s| *s == self.sector).unwrap_or(0)
            };
            let next = (current as isize + vertical).rem_euclid(1 + sectors.len() as isize);
            self.select_destination((next > 0).then(|| sectors[next as usize - 1]));
        }
        if board {
            self.aboard = !self.aboard;
        }
        let mut action = Action::None;
        egui::Area::new(Id::unique("deployment"))
            .fixed_pos(screen.min)
            .movable(false)
            .fade_in(false)
            .constrain(false)
            .show(ctx, |ui| {
                ui.set_min_size(screen.size());
                let s = (screen.width() / 1240.)
                    .min(screen.height() / 720.)
                    .max(0.1);
                let origin = screen.center_top() + vec2(0., (screen.height() - 720. * s) * 0.5);
                let margin = (screen.width() * 0.033).min(70. * s);
                let left = Rail {
                    ui,
                    s,
                    anchor: Pos2::new(screen.left() + margin, origin.y),
                };
                let right = Rail {
                    ui,
                    s,
                    anchor: Pos2::new(screen.right() - margin - 300. * s, origin.y),
                };
                let middle = Rect::from_min_max(left.at(300., 0.), right.at(0., 720.));
                scrim(ui, screen, middle);
                if self.roster(&left) {
                    action = Action::Back;
                }
                if self.launch(&right, variants) {
                    action = Action::Deploy;
                }
                self.inspect(ui, middle, s);
            });
        if action == Action::None && launch {
            return Action::Deploy;
        }
        action
    }

    fn inspect(&mut self, ui: &Ui, area: Rect, s: f32) {
        let viewer = ui.interact(
            area,
            ui.scope_id().with("turntable"),
            Sense::click_and_drag(),
        );
        let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.08);
        if viewer.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            self.zoom_target = (self.zoom_target + scroll * 0.0035).clamp(0., 1.);
        }
        if viewer.double_clicked() {
            self.rotate_to(0.);
            self.zoom_target = 0.;
            self.elevation = 0.;
        } else if viewer.dragged() {
            let delta = viewer.drag_delta() / s;
            let turn = delta.x * 0.009;
            self.turn += turn;
            self.glide = (turn / dt).clamp(-3., 3.);
            self.elevation = (self.elevation + delta.y * 0.007).clamp(-2.2, 1.25);
        } else {
            let damping = (-6. * dt).exp();
            self.turn += self.glide * (1. - damping) / 6.;
            self.glide *= damping;
        }
        self.zoom += (self.zoom_target - self.zoom) * (1. - (-12. * dt).exp());
        if viewer.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else {
            viewer.on_hover_cursor(CursorIcon::Grab);
        }

        let p = ui.painter();
        let center = area.center_bottom() - vec2(0., 51. * s);
        let hint = Rect::from_center_size(center, vec2(451., 33.) * s);
        p.rect_filled(hint, 1., Color32::from_rgba_unmultiplied(8, 15, 23, 207));
        p.text(
            center,
            Align2::CENTER_CENTER,
            "DRAG   Rotate     SCROLL   Zoom     DOUBLE-CLICK   Reset",
            FontId::monospace(12. * s),
            IVORY,
        );
    }

    fn roster(&mut self, rail: &Rail<'_>) -> bool {
        let ink = accent(self.kind.faction());
        rail.tag(0., 48., "BARN HANGAR   /   SOLO PRACTICE", ink);
        rail.head(0., 82., "FRAME DEPLOYMENT", 27., IVORY);
        for (faction, y) in [
            (Faction::ContinentalMilitia, 132.),
            (Faction::OrbitalCrown, 392.),
        ] {
            let color = accent(faction);
            crest(rail, faction, y);
            rail.head(31., y, faction.label(), 15., color);
            rail.end(
                299.,
                y,
                if faction == Faction::ContinentalMilitia {
                    "GEN-II"
                } else {
                    "GEN-IV"
                },
                color,
            );
            for (i, kind) in FrameModelKind::standard_for_faction(faction)
                .into_iter()
                .enumerate()
            {
                let y = y + 46. + i as f32 * 51.;
                let name = kind.display_name();
                let selected = self.kind == kind;
                let row = rail.rect(0., y, 300., 47.);
                let (clicked, fg) = rail.choice(row, name, selected, color);
                if clicked {
                    self.kind = kind;
                }
                rail.head(16., y, name, 14.5, fg);
                rail.end(
                    288.,
                    y,
                    kind.role().label(),
                    if selected { INK } else { LIGHT },
                );
            }
        }
        let (back, fg) = rail.choice(rail.rect(0., 660., 135., 40.), "Back", false, ink);
        rail.head(14., 660., "BACK", 15., fg);
        rail.end(122., 660., "ESC", LIGHT);
        rail.end(299., 660., "LEFT / RIGHT   Cycle", LIGHT);
        back
    }

    fn launch(&mut self, rail: &Rail<'_>, variants: &FrameVariantCatalog) -> bool {
        let spec = variants.spec(self.kind);
        let color = accent(spec.faction);
        rail.tag(0., 48., spec.role.label(), color);
        rail.end(300., 48., self.kind.short_tag(), color);
        let size = if self.kind == FrameModelKind::LonghunterRifleman {
            21.
        } else {
            26.
        };
        rail.head(0., 82., self.kind.display_name(), size, IVORY);
        rail.head(0., 114., spec.primary_weapon.display_name(), 14., LIGHT);
        let stats = [
            (
                "Core armor",
                spec.max_core_armor,
                format!("{:.0}", spec.max_core_armor),
            ),
            (
                "Walk",
                spec.walk_speed,
                format!("{:.1} m/s", spec.walk_speed),
            ),
            (
                "Dash",
                spec.dash_speed,
                format!("{:.1} m/s", spec.dash_speed),
            ),
        ];
        let mut maximum = [0.0f32; 3];
        for other in variants.all() {
            for (max, v) in
                maximum
                    .iter_mut()
                    .zip([other.max_core_armor, other.walk_speed, other.dash_speed])
            {
                *max = max.max(v);
            }
        }
        for (i, (label, value, text)) in stats.into_iter().enumerate() {
            let y = 153. + 29. * i as f32;
            rail.label(0., y, label, 15., IVORY);
            let ratio = value / maximum[i];
            let fill =
                rail.ui
                    .ctx()
                    .animate_value_with_time(rail.ui.scope_id().with(label), ratio, 0.18);
            let p = rail.ui.painter();
            p.rect_filled(
                rail.rect(94., y, 121., 6.),
                0.,
                Color32::from_white_alpha(45),
            );
            p.rect_filled(rail.rect(94., y, 121. * fill, 6.), 0., color);
            rail.end(300., y, &text, IVORY);
        }
        rail.rule(242.);
        rail.tag(0., 265., "PRACTICE SECTOR", color);
        rail.end(300., 265., "UP / DOWN", LIGHT);
        for (i, (label, destination)) in std::iter::once(("BREACH YARD", None))
            .chain(
                DeploymentSector::ALL
                    .into_iter()
                    .map(|s| (s.display_name(), Some(s))),
            )
            .enumerate()
        {
            let y = 302. + i as f32 * 40.;
            let selected = destination == (!self.yard).then_some(self.sector);
            let (clicked, fg) = rail.choice(rail.rect(0., y, 300., 36.), label, selected, color);
            if clicked {
                self.select_destination(destination);
            }
            rail.head(13., y, label, 14., fg);
            if destination.is_none() {
                rail.end(287., y, "DESTRUCTION", if selected { INK } else { color });
            }
        }
        let hint = if self.yard {
            "Space jump  ·  Hold F to charge  ·  T reset"
        } else {
            match self.sector {
                DeploymentSector::Courtyard => "Ram the workshop with the Ironwall.",
                DeploymentSector::ConcordValley => "Fight for the mill and covered bridge.",
                DeploymentSector::CoastalStarFort => "Explore the fort and coastal defenses.",
            }
        };
        rail.label(0., 468., hint, 14., LIGHT);
        rail.rule(494.);
        rail.tag(0., 519., "STARTING POSITION", color);
        rail.end(300., 519., "SPACE", LIGHT);
        for (x, aboard, label) in [(0., true, "IN FRAME"), (154., false, "ON FOOT")] {
            let (clicked, fg) = rail.choice(
                rail.rect(x, 558., 146., 41.),
                label,
                self.aboard == aboard,
                color,
            );
            if clicked {
                self.aboard = aboard;
            }
            rail.head(x + 23., 558., label, 15., fg);
        }
        rail.label(
            0.,
            601.,
            if self.aboard {
                "F3  Change Frame during practice"
            } else {
                "E  Board the Frame beside you"
            },
            14.,
            LIGHT,
        );
        let rect = rail.rect(0., 658., 300., 55.);
        let clicked = rail.button(rect, "DEPLOY");
        let p = rail.ui.painter();
        p.rect_filled(
            rect,
            0.,
            if clicked.hovered() || clicked.has_focus() {
                IVORY
            } else {
                color
            },
        );
        p.rect_stroke(
            rect.shrink(3. * rail.s),
            0.,
            Stroke::new(rail.s, INK.gamma_multiply(0.52)),
            egui::StrokeKind::Inside,
        );
        rail.head(17., 658., "DEPLOY", 21., INK);
        rail.end(282., 658., "ENTER   >>", INK);
        clicked.clicked()
    }
}

/// Uniform logical dimensions in either side of the viewing port.
struct Rail<'a> {
    ui: &'a Ui,
    anchor: Pos2,
    s: f32,
}

impl Rail<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.anchor + vec2(x, y) * self.s
    }

    fn rect(&self, x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect::from_min_size(self.at(x, y - 0.5 * height), vec2(width, height) * self.s)
    }

    fn button(&self, rect: Rect, label: &str) -> egui::Response {
        let r = self
            .ui
            .interact(rect, self.ui.scope_id().with(label), Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        r.on_hover_cursor(CursorIcon::PointingHand)
    }

    fn choice(&self, rect: Rect, label: &str, selected: bool, color: Color32) -> (bool, Color32) {
        let response = self.button(rect, label);
        let hot = response.hovered() || response.has_focus();
        let fade = self.ui.ctx().animate_bool_with_time(response.id, hot, 0.1);
        let p = self.ui.painter();
        if selected {
            p.rect_filled(rect, 0., color);
            p.vline(
                rect.left() + self.s * 5.,
                rect.y_range(),
                Stroke::new(self.s, INK.gamma_multiply(0.46)),
            );
        } else {
            p.rect_filled(rect, 0., Color32::from_rgba_unmultiplied(38, 52, 64, 180));
            p.rect_filled(rect, 0., color.gamma_multiply(fade * 0.15));
            if fade > 0. {
                p.vline(
                    rect.left() + self.s,
                    rect.y_range(),
                    Stroke::new(3. * self.s, color.gamma_multiply(fade)),
                );
            }
        }
        (
            response.clicked(),
            if selected {
                INK
            } else if hot {
                color
            } else {
                IVORY
            },
        )
    }

    fn tag(&self, x: f32, y: f32, label: &str, color: Color32) {
        self.ui.painter().text(
            self.at(x, y),
            Align2::LEFT_CENTER,
            label,
            FontId::monospace(self.s * 14.),
            color,
        );
    }

    fn head(&self, x: f32, y: f32, label: &str, pt: f32, color: Color32) {
        self.ui.painter().text(
            self.at(x, y),
            Align2::LEFT_CENTER,
            label,
            display_font(self.ui.ctx(), self.s * pt),
            color,
        );
    }

    fn end(&self, x: f32, y: f32, label: &str, color: Color32) {
        self.ui.painter().text(
            self.at(x, y),
            Align2::RIGHT_CENTER,
            label,
            FontId::monospace(self.s * 12.5),
            color,
        );
    }

    fn label(&self, x: f32, y: f32, label: &str, pt: f32, color: Color32) {
        self.ui.painter().text(
            self.at(x, y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(self.s * pt),
            color,
        );
    }

    fn rule(&self, y: f32) {
        self.ui.painter().line_segment(
            [self.at(0., y), self.at(300., y)],
            Stroke::new(self.s, Color32::from_white_alpha(52)),
        );
    }
}

fn scrim(ui: &Ui, screen: Rect, center: Rect) {
    // Darken the edges under typography. Leave the live Chassis clear.
    for (edge, inner, sign) in [
        (screen.left(), center.left(), 1.),
        (screen.right(), center.right(), -1.),
    ] {
        let mut mesh = egui::Mesh::default();
        for (i, (x, alpha)) in [
            (edge, 251),
            (inner, 215),
            (inner + sign * center.width() * 0.21, 0),
        ]
        .into_iter()
        .enumerate()
        {
            let c = Color32::from_rgba_unmultiplied(7, 13, 22, alpha);
            mesh.colored_vertex(Pos2::new(x, screen.top()), c);
            mesh.colored_vertex(Pos2::new(x, screen.bottom()), c);
            if i != 0 {
                let n = (i * 2) as u32;
                mesh.add_triangle(n - 2, n - 1, n);
                mesh.add_triangle(n - 1, n, n + 1);
            }
        }
        ui.painter().add(mesh);
    }
}

fn crest(rail: &Rail<'_>, faction: Faction, y: f32) {
    let color = accent(faction);
    let p = rail.ui.painter();
    let c = rail.at(11., y);
    if faction == Faction::ContinentalMilitia {
        let mut star = egui::Mesh::default();
        star.colored_vertex(c, color);
        for i in 0..10 {
            let a = i as f32 * std::f32::consts::TAU / 10. - std::f32::consts::FRAC_PI_2;
            let r = if i % 2 == 0 { 11. } else { 4.8 };
            star.colored_vertex(c + Vec2::angled(a) * r * rail.s, color);
        }
        for i in 0..10 {
            star.add_triangle(0, i + 1, (i + 1) % 10 + 1);
        }
        p.add(star);
    } else {
        let pt = |x, y| c + vec2(x, y) * rail.s;
        let stroke = Stroke::new(2.0 * rail.s, color);
        p.add(egui::Shape::closed_line(
            vec![
                pt(-8., 4.),
                pt(-10., -5.),
                pt(-4., -1.),
                pt(0., -8.),
                pt(4., -1.),
                pt(10., -5.),
                pt(8., 4.),
            ],
            stroke,
        ));
        p.line_segment([pt(-8., 8.), pt(8., 8.)], stroke);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_turntable_starts_in_the_sapper_and_cycles_both_factions() {
        let mut deck = Deck::default();
        assert!(deck.aboard && deck.yard);
        assert_eq!(deck.kind, FrameModelKind::IronwallSapper);
        for kind in FrameModelKind::ROSTER_ALL
            .into_iter()
            .cycle()
            .skip(2)
            .take(8)
        {
            assert_eq!(deck.kind, kind);
            deck.cycle(1);
        }
        deck.cycle(-3);
        assert_eq!(deck.kind, FrameModelKind::Arbalest);
        let camera = deck.camera(0.);
        deck.rotate_to(1.4);
        assert_eq!(deck.turn(), 1.4);
        assert_eq!(deck.camera(0.).eye, camera.eye);
    }

    #[test]
    fn keyboard_selects_a_destination_then_launches_once() {
        let ctx = Context::default();
        let variants = FrameVariantCatalog::default();
        let mut deck = Deck::default();
        let mut action = Action::None;
        for key in [Key::ArrowLeft, Key::ArrowUp, Key::Space, Key::Enter] {
            let mut input = egui::RawInput::default();
            input.events.push(egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
            let mut result = ctx.run_ui(input, |ui| action = deck.draw(ui.ctx(), &variants));
            result.textures_delta.clear();
        }
        assert_eq!(action, Action::Deploy);
        assert_eq!(deck.kind, FrameModelKind::RangerCourier);
        assert_eq!(deck.sector, DeploymentSector::CoastalStarFort);
        assert!(!deck.yard && !deck.aboard);
    }

    #[test]
    fn every_frame_fits_the_instrument_panels() {
        let ctx = Context::default();
        ctx.set_fonts(crate::fonts::game_fonts());
        let variants = FrameVariantCatalog::default();
        let mut deck = Deck::default();
        for size in [vec2(1024., 576.), vec2(1280., 720.), vec2(1920., 1080.)] {
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            for kind in FrameModelKind::ROSTER_ALL {
                deck.kind = kind;
                let mut draw = || {
                    let mut result = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(screen),
                            ..Default::default()
                        },
                        |ui| {
                            assert_eq!(deck.draw(ui.ctx(), &variants), Action::None);
                        },
                    );
                    result.textures_delta.clear();
                    result.shapes
                };
                let _ = draw();
                let mut shown = false;
                let mut labels = Vec::new();
                for clipped in draw() {
                    let egui::Shape::Text(t) = clipped.shape else {
                        continue;
                    };
                    let text = t.galley.text().to_owned();
                    shown |= text == kind.display_name();
                    let rect = t.visual_bounding_rect();
                    assert!(screen.contains_rect(rect), "{text} outside {size:?}");
                    for (other, bounds) in &labels {
                        assert!(
                            !rect.intersects(*bounds),
                            "{other} and {text} overlap at {size:?}"
                        );
                    }
                    labels.push((text, rect));
                }
                assert!(shown);
            }
        }
    }
}
