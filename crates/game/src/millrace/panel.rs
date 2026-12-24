//! Concord Valley briefing and after-action report. The live Sector stays visible on the right.
use super::{Mission, Stage};
use crate::menu_ui::display_font;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, vec2};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Action {
    #[default]
    None,
    Deploy,
    Title,
}

const GOLD: Color32 = Color32::from_rgb(246, 202, 119);
const IVORY: Color32 = Color32::from_rgb(248, 244, 230);
const SILVER: Color32 = Color32::from_rgb(188, 207, 220);
const RED: Color32 = Color32::from_rgb(255, 149, 126);
const INK: Color32 = Color32::from_rgb(11, 19, 28);
const WIDTH: f32 = 452.;

const ORDERS: [(&str, &str); 4] = [
    (
        "Board the Ironwall Sapper",
        "Press E. Cross the creek north of the covered bridge.",
    ),
    (
        "Breach the foundry",
        "Fire at the bricks above the balcony. Click for each shot.",
    ),
    (
        "Silence the Arbalest",
        "Hit its torso or weapon arm. Right-click to block.",
    ),
    (
        "Hold Foundry Mill  [B]",
        "Stop the counterattack. Cover the crew for 10 seconds.",
    ),
];

fn clock(ticks: u32) -> String {
    let seconds = ticks / 60;
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

pub(crate) fn draw(ctx: &egui::Context, result: Option<&Mission>) -> Action {
    let screen = ctx.content_rect();
    let mut action = Action::None;
    egui::Area::new(egui::Id::unique("millrace_panel"))
        .fixed_pos(screen.min)
        .movable(false)
        .fade_in(false)
        .constrain(false)
        .show(ctx, |ui| {
            ui.set_min_size(screen.size());
            let scale = (screen.height() / 720.).min(screen.width() / 820.).max(0.1);
            let sheet = Sheet {
                ui,
                scale,
                origin: screen.left_center()
                    + vec2((screen.width() * 0.05).min(72. * scale), -360. * scale),
            };
            sheet.shade(screen);
            if let Some(mission) = result {
                sheet.report(mission);
            } else {
                sheet.briefing();
            }
            sheet.orders(result);
            let primary = if result.is_some() { "REPLAY" } else { "DEPLOY" };
            if sheet.button(0., 157., "TITLE", "ESC", false) {
                action = Action::Title;
            }
            if sheet.button(169., WIDTH - 169., primary, "ENTER", true) {
                action = Action::Deploy;
            }
        });
    action
}

struct Sheet<'a> {
    ui: &'a Ui,
    origin: Pos2,
    scale: f32,
}

impl Sheet<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y) * self.scale
    }

    fn shade(&self, screen: Rect) {
        let mut mesh = egui::Mesh::default();
        for (i, (x, alpha)) in [
            (screen.left(), 250),
            (self.at(WIDTH, 0.).x, 223),
            (self.at(WIDTH + 214., 0.).x, 0),
        ]
        .into_iter()
        .enumerate()
        {
            let color = Color32::from_rgba_unmultiplied(7, 14, 23, alpha);
            mesh.colored_vertex(Pos2::new(x, screen.top()), color);
            mesh.colored_vertex(Pos2::new(x, screen.bottom()), color);
            if i > 0 {
                let n = i as u32 * 2;
                mesh.add_triangle(n - 2, n - 1, n);
                mesh.add_triangle(n, n - 1, n + 1);
            }
        }
        self.ui.painter().add(mesh);
    }

    fn title(&self, x: f32, y: f32, label: &str, size: f32, color: Color32) {
        self.ui.painter().text(
            self.at(x, y),
            Align2::LEFT_CENTER,
            label,
            display_font(self.ui.ctx(), size * self.scale),
            color,
        );
    }

    fn label(&self, x: f32, y: f32, label: &str, color: Color32) {
        self.ui.painter().text(
            self.at(x, y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(16. * self.scale),
            color,
        );
    }

    fn tag(&self, x: f32, y: f32, label: &str, color: Color32) {
        self.ui.painter().text(
            self.at(x, y),
            Align2::LEFT_CENTER,
            label,
            FontId::monospace(13. * self.scale),
            color,
        );
    }

    fn rule(&self, y: f32) {
        self.ui.painter().line_segment(
            [self.at(0., y), self.at(WIDTH, y)],
            Stroke::new(self.scale, Color32::from_white_alpha(55)),
        );
    }

    fn briefing(&self) {
        self.tag(0., 44., "CONTINENTAL MILITIA   /   CONCORD VALLEY", GOLD);
        self.rule(65.);
        self.title(0., 98., "OPERATION MILLRACE", 37., IVORY);
        self.label(
            0.,
            137.,
            "Get the foundry crew out before the Crown closes the valley.",
            IVORY,
        );
        self.route();
        self.tag(0., 305., "MISSION ORDERS", GOLD);
        self.tag(
            317.,
            305.,
            &format!("{}   /   SOLO", clock(super::DEADLINE)),
            GOLD,
        );
        self.label(
            0.,
            585.,
            "Keep the Sapper intact. Deploy to start the clock.",
            IVORY,
        );
    }

    fn route(&self) {
        let p = self.ui.painter();
        let map = Rect::from_min_max(self.at(0., 164.), self.at(WIDTH, 273.));
        p.rect_filled(map, 0., Color32::from_rgb(24, 39, 51));
        let grid = Stroke::new(self.scale, Color32::from_white_alpha(12));
        for i in 1..18 {
            p.vline(self.at(i as f32 * WIDTH / 18., 0.).x, map.y_range(), grid);
        }
        for i in 1..5 {
            p.hline(map.x_range(), self.at(0., 164. + i as f32 * 22.).y, grid);
        }
        // North is up. The Sapper crosses the stream beside the low bridge roof.
        let a = |x, y| self.at(x, y);
        let stroke = |w, c| Stroke::new(w * self.scale, c);
        p.add(egui::Shape::line(
            vec![a(125., 164.), a(142., 210.), a(128., 273.)],
            stroke(19., Color32::from_rgb(40, 80, 106)),
        ));
        let bridge = Rect::from_min_max(a(101., 207.), a(175., 227.));
        p.rect_filled(bridge, 0., INK);
        p.rect_stroke(bridge, 0., stroke(1., SILVER), egui::StrokeKind::Inside);
        for i in 1..7 {
            p.vline(
                a(102. + 10. * i as f32, 0.).x,
                bridge.y_range(),
                stroke(1., SILVER.gamma_multiply(0.5)),
            );
        }
        let mill = a(279., 217.);
        p.circle_filled(mill, 20. * self.scale, GOLD.gamma_multiply(0.12));
        p.circle_stroke(mill, 20. * self.scale, stroke(1., GOLD));
        p.add(egui::Shape::line(
            vec![
                a(32., 204.),
                a(69., 204.),
                a(87., 186.),
                a(194., 186.),
                a(225., 217.),
                a(256., 217.),
            ],
            stroke(2.5, GOLD),
        ));
        p.add(egui::Shape::line(
            vec![a(177., 181.), a(184., 186.), a(177., 191.)],
            stroke(2., GOLD),
        ));
        p.circle_filled(a(32., 204.), 5. * self.scale, GOLD);
        self.title(273., 217., "B", 17., GOLD);
        for i in 0..8 {
            let x = 308. + i as f32 * 10.;
            p.line_segment([a(x, 217.), a(x + 5., 217.)], stroke(1.5, RED));
        }
        p.add(egui::Shape::closed_line(
            vec![a(396., 206.), a(407., 217.), a(396., 228.), a(385., 217.)],
            stroke(2., RED),
        ));
        p.circle_filled(a(396., 217.), 3. * self.scale, RED);
        for (x, text, color) in [
            (10., "SAPPER", GOLD),
            (102., "A  BRIDGE", SILVER),
            (239., "MILL YARD", GOLD),
            (363., "ARBALEST", RED),
        ] {
            self.tag(x, 255., text, color);
        }
        self.tag(431., 180., "N", SILVER);
        p.arrow(
            a(435., 209.),
            vec2(0., -18.) * self.scale,
            stroke(1.5, SILVER),
        );
    }

    fn report(&self, mission: &Mission) {
        self.tag(0., 44., "OPERATION MILLRACE   /   MISSION REPORT", GOLD);
        self.rule(65.);
        let won = matches!(mission.stage, Stage::Won);
        if won {
            self.title(0., 98., "CREW EVACUATED", 37., IVORY);
            self.label(
                0.,
                137.,
                "The crew is clear. The Militia holds Foundry Mill.",
                IVORY,
            );
        } else {
            self.title(0., 98., "EVACUATION FAILED", 37., RED);
            self.label(
                0.,
                137.,
                mission.failure.unwrap_or("The crew could not get through."),
                IVORY,
            );
        }
        self.rule(173.);
        let tenths = mission.hold_ticks / 6;
        let stats = [
            (0., "ELAPSED", clock(mission.ticks)),
            (
                145.,
                "TIME HELD",
                format!("{}.{} s", tenths / 10, tenths % 10),
            ),
            (302., "SAPPER ARMOR", format!("{:.0}%", mission.hull * 100.)),
        ];
        for (x, name, value) in stats {
            self.tag(x, 204., name, SILVER);
            self.title(x, 239., &value, 28., IVORY);
        }
        self.rule(273.);
        self.tag(0., 305., "OBJECTIVES", GOLD);
        self.tag(
            332.,
            305.,
            &format!("{} / 4 COMPLETE", mission.completed),
            GOLD,
        );
        self.label(0., 585., "Your campaign progress stays unchanged.", SILVER);
    }

    fn orders(&self, result: Option<&Mission>) {
        for (i, &(title, tip)) in ORDERS.iter().enumerate() {
            let y = 341. + i as f32 * 58.;
            if let Some(m) = result {
                let p = self.ui.painter();
                let pen = |c| Stroke::new(2. * self.scale, c);
                if i < m.completed {
                    p.add(egui::Shape::line(
                        vec![self.at(1., y), self.at(6., y + 5.), self.at(16., y - 6.)],
                        pen(GOLD),
                    ));
                } else if i == m.completed {
                    for sign in [-1., 1.] {
                        p.line_segment(
                            [self.at(3., y - sign * 5.), self.at(13., y + sign * 5.)],
                            pen(RED),
                        );
                    }
                } else {
                    p.line_segment([self.at(3., y), self.at(13., y)], pen(SILVER));
                }
            } else {
                self.tag(0., y, &format!("{:02}", i + 1), GOLD);
            }
            self.title(34., y, title, 18., IVORY);
            self.label(34., y + 22., tip, SILVER);
        }
        self.rule(562.);
    }

    fn button(&self, x: f32, width: f32, label: &str, key: &str, primary: bool) -> bool {
        let bounds = Rect::from_min_max(self.at(x, 619.), self.at(x + width, 675.));
        let r = self
            .ui
            .interact(bounds, self.ui.scope_id().with(label), Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        let hot = r.hovered() || r.has_focus();
        let p = self.ui.painter();
        let accent = if hot { IVORY } else { GOLD };
        let fg = if primary { INK } else { accent };
        p.rect_filled(bounds, 0., if primary { accent } else { INK });
        p.rect_stroke(
            bounds.shrink(3. * self.scale),
            0.,
            Stroke::new(self.scale, if hot { fg } else { fg.gamma_multiply(0.5) }),
            egui::StrokeKind::Inside,
        );
        self.title(x + 17., 647., label, 19., fg);
        self.ui.painter().text(
            self.at(x + width - 17., 647.),
            Align2::RIGHT_CENTER,
            key,
            FontId::monospace(14. * self.scale),
            fg,
        );
        r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }
}

#[test]
fn briefing_and_reports_fit_and_accept_deploy_or_replay() {
    let (_, mut mission) = super::route::tests::fresh();
    check_sheet(None);
    mission.fail("The Ironwall Sapper was destroyed.");
    check_sheet(Some(&mission));
    mission.stage = Stage::Won;
    mission.failure = None;
    mission.completed = 4;
    mission.ticks = 1526;
    mission.hold_ticks = super::HOLD;
    check_sheet(Some(&mission));
}

#[cfg(test)]
fn check_sheet(result: Option<&Mission>) {
    use egui::{Context, Event, PointerButton, RawInput};

    for (width, height) in [(960., 540.), (1280., 720.), (1600., 900.)] {
        let ctx = Context::default();
        ctx.set_fonts(crate::fonts::game_fonts());
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, height));
        let pass = |events| {
            let mut action = Action::None;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| action = draw(ui.ctx(), result),
            );
            output.textures_delta.clear();
            (output.shapes, action)
        };
        // egui measures each area before it becomes interactive.
        let _ = pass(vec![]);
        let _ = pass(vec![]);
        let (shapes, _) = pass(vec![]);
        let mut buttons = Vec::new();
        for clipped in shapes {
            if let egui::Shape::Text(text) = clipped.shape {
                let rect = text.visual_bounding_rect();
                let label = text.galley.text();
                assert!(clipped.clip_rect.contains_rect(rect), "clipped {label}");
                assert!(
                    rect.right() < screen.center().x,
                    "{label} covers the Sector"
                );
                match label {
                    "DEPLOY" | "REPLAY" => buttons.push((rect.center(), Action::Deploy)),
                    "TITLE" => buttons.push((rect.center(), Action::Title)),
                    _ => {}
                }
            }
        }
        assert_eq!(buttons.len(), 2);
        for (pos, expected) in buttons {
            let button = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let _ = pass(vec![Event::PointerMoved(pos), button(true)]);
            assert_eq!(pass(vec![button(false)]).1, expected);
        }
    }
}
